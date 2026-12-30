//! Scanning on Windows, with Windows' own advertisement watcher.
//!
//! `btleplug` cannot be used to scan here: on Windows it reports a device's
//! service UUIDs only when one appears for the first time, so a phone would be
//! heard once and then seem to leave. The watcher reports every advertisement,
//! with that advertisement's UUIDs and signal strength. `btleplug` still
//! reports whether the radio is on, and writes statuses.

use std::sync::Arc;
use std::time::Duration;

use btleplug::api::{BDAddr, Central as _, CentralEvent, CentralState, Manager as _};
use btleplug::platform::{Adapter, Manager, PeripheralId};
use chrono::Utc;
use futures::StreamExt as _;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use uuid::Uuid;
use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
    BluetoothLEAdvertisementWatcherStoppedEventArgs, BluetoothLEScanningMode,
};
use windows::Foundation::TypedEventHandler;
use windows::core::Ref;

use super::{Radio, frames, locked, stop_reason};
use crate::transport::{Handle, Sighting, StopReason, TransportEvent};

/// What Windows reports when it has no signal strength.
const NO_SIGNAL: i16 = -127;

/// A running watcher, stopped when dropped.
struct Watcher {
    watcher: BluetoothLEAdvertisementWatcher,
    received: i64,
    stopped: i64,
    /// Says why Windows stopped the watcher by itself.
    ended: UnboundedReceiver<String>,
}

impl Watcher {
    fn start(
        radio: Arc<Radio>,
        events: UnboundedSender<TransportEvent>,
    ) -> windows::core::Result<Self> {
        let watcher = BluetoothLEAdvertisementWatcher::new()?;
        watcher.SetScanningMode(BluetoothLEScanningMode::Passive)?;

        let received = watcher.Received(&TypedEventHandler::new(
            move |_, args: Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
                let args = args.ok()?;
                let guids = args.Advertisement()?.ServiceUuids()?;
                let services: Vec<Uuid> = guids
                    .into_iter()
                    .map(|guid| Uuid::from_u128(guid.to_u128()))
                    .collect();
                let rssi = args.RawSignalStrengthInDBm()?;
                report(&radio, &events, args.BluetoothAddress()?, &services, rssi);
                Ok(())
            },
        ))?;
        let (sender, ended) = unbounded_channel();
        let stopped = watcher.Stopped(&TypedEventHandler::new(
            move |_, args: Ref<BluetoothLEAdvertisementWatcherStoppedEventArgs>| {
                let error = args.ok()?.Error()?;
                let _ = sender.send(format!("Windows stopped scanning: {error:?}"));
                Ok(())
            },
        ))?;
        watcher.Start()?;
        Ok(Self {
            watcher,
            received,
            stopped,
            ended,
        })
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // Nothing can be done if these fail, and the handlers go first so that
        // stopping is not reported as a failure.
        let _ = self.watcher.RemoveStopped(self.stopped);
        let _ = self.watcher.RemoveReceived(self.received);
        let _ = self.watcher.Stop();
    }
}

/// Turns one advertisement into sightings.
fn report(
    radio: &Radio,
    events: &UnboundedSender<TransportEvent>,
    address: u64,
    services: &[Uuid],
    rssi: i16,
) {
    let found = frames(services, Some(rssi).filter(|&r| r != NO_SIGNAL));
    let Ok(address) = BDAddr::try_from(address) else {
        return;
    };
    let handle = Handle(address.to_string());
    for (frame, rssi) in found {
        {
            let mut peripherals = locked(&radio.peripherals);
            // Phones change address, so old entries are dropped now and then.
            if peripherals.len() >= radio.max_devices {
                peripherals.clear();
            }
            peripherals.insert(handle.clone(), PeripheralId::from(address));
        }
        let _ = events.send(TransportEvent::Sighting(Sighting {
            frame,
            rssi,
            at: Utc::now(),
            handle: handle.clone(),
        }));
    }
}

/// Whether the radio turns out to be off, allowing it 2 seconds to say so.
async fn turned_off(adapter: &Adapter) -> bool {
    for _ in 0..10 {
        if let Ok(CentralState::PoweredOff) = adapter.adapter_state().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    false
}

/// Runs one adapter until it fails.
pub(super) async fn scan_once(
    radio: &Arc<Radio>,
    events: &UnboundedSender<TransportEvent>,
) -> (StopReason, String) {
    let failed = |e: btleplug::Error| (stop_reason(&e), e.to_string());
    let set_up = async {
        let adapters = Manager::new().await?.adapters().await?;
        let adapter = adapters
            .into_iter()
            .next()
            .ok_or(btleplug::Error::NoAdapterAvailable)?;
        // Listen before asking for the state, so no change is missed.
        let stream = adapter.events().await?;
        let state = adapter.adapter_state().await?;
        Ok::<_, btleplug::Error>((adapter, stream, state))
    };
    let (adapter, mut stream, mut state) = match set_up.await {
        Ok(parts) => parts,
        Err(e) => return failed(e),
    };
    *locked(&radio.adapter) = Some(adapter.clone());
    let mut watcher = None;

    loop {
        match state {
            CentralState::PoweredOn => {
                drop(watcher.take());
                watcher = match Watcher::start(radio.clone(), events.clone()) {
                    Ok(started) => Some(started),
                    Err(e) => return (StopReason::AdapterError, e.to_string()),
                };
                log::info!("scanning");
                let _ = events.send(TransportEvent::ScanningStarted);
            }
            CentralState::PoweredOff => {
                watcher = None;
                log::info!("Bluetooth is off");
                let stopped = TransportEvent::ScanningStopped(StopReason::BluetoothOff);
                let _ = events.send(stopped);
            }
            CentralState::Unknown => {
                return (StopReason::AdapterError, "Bluetooth is not ready".into());
            }
        }
        state = loop {
            let ended = async {
                match watcher.as_mut() {
                    Some(running) => running.ended.recv().await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                event = stream.next() => match event {
                    None => return (StopReason::AdapterError, "the event stream ended".into()),
                    Some(CentralEvent::StateUpdate(new)) => break new,
                    Some(_) => {}
                },
                why = ended => {
                    // Turning Bluetooth off also stops the watcher, perhaps
                    // before the radio reads as off.
                    if turned_off(&adapter).await {
                        break CentralState::PoweredOff;
                    }
                    let why = why.unwrap_or_else(|| "the watcher went away".into());
                    return (StopReason::AdapterError, why);
                }
            }
        };
    }
}
