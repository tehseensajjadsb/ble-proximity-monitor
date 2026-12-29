//! Real Bluetooth, using `btleplug` (spec sections 9, 10 and 13). The radio
//! handling is the one proven by the milestone 0 scanner.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use btleplug::api::{Central as _, CentralEvent, CentralState, Manager as _, Peripheral as _};
use btleplug::api::{ScanFilter, WriteType};
use btleplug::platform::{Adapter, Manager, Peripheral, PeripheralId};
use chrono::Utc;
use futures::StreamExt as _;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::{sleep, timeout};
use uuid::Uuid;

use super::{Handle, SendError, Sighting, StopReason, Transport, TransportEvent};
use crate::protocol::{Frame, STATUS_CHARACTERISTIC_UUID, STATUS_SERVICE_UUID, Status};

/// Before trying the adapter again after a failure.
const RETRY: Duration = Duration::from_secs(5);
/// Connect, discover and write. With the disconnect, at most 10 seconds.
const WRITE_TIMEOUT: Duration = Duration::from_secs(8);
const DISCONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// CoreBluetooth reports 127 when it has no signal strength for a packet.
const RSSI_UNAVAILABLE: i16 = 127;

#[derive(Default)]
struct Radio {
    adapter: Mutex<Option<Adapter>>,
    /// Phones heard, to connect back to. In memory only.
    peripherals: Mutex<HashMap<Handle, PeripheralId>>,
    /// One connection at a time.
    connection: tokio::sync::Mutex<()>,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct BleTransport {
    radio: Arc<Radio>,
    events: Option<UnboundedReceiver<TransportEvent>>,
}

impl BleTransport {
    /// The transport, and the task that scans. The caller spawns the task.
    pub fn new() -> (Self, impl Future<Output = ()> + Send + 'static) {
        let radio = Arc::new(Radio::default());
        let (sender, receiver) = unbounded_channel();
        let transport = Self {
            radio: radio.clone(),
            events: Some(receiver),
        };
        (transport, scan(radio, sender))
    }
}

/// Scans for as long as the app runs, starting over after any failure.
async fn scan(radio: Arc<Radio>, events: UnboundedSender<TransportEvent>) {
    while !events.is_closed() {
        let (reason, error) = scan_once(&radio, &events).await;
        log::warn!("scanning stopped: {error}");
        eprintln!("scanning stopped: {error}");
        *locked(&radio.adapter) = None;
        let _ = events.send(TransportEvent::ScanningStopped(reason));
        sleep(RETRY).await;
    }
}

fn stop_reason(error: &btleplug::Error) -> StopReason {
    match error {
        btleplug::Error::PermissionDenied => StopReason::PermissionMissing,
        _ => StopReason::AdapterError,
    }
}

/// Runs one adapter until it fails.
async fn scan_once(
    radio: &Radio,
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

    loop {
        match state {
            CentralState::PoweredOn => {
                // An empty filter: every phone has its own UUID.
                if let Err(e) = adapter.start_scan(ScanFilter::default()).await {
                    return failed(e);
                }
                let _ = events.send(TransportEvent::ScanningStarted);
            }
            CentralState::PoweredOff => {
                let stopped = TransportEvent::ScanningStopped(StopReason::BluetoothOff);
                let _ = events.send(stopped);
            }
            // Also how a refused permission shows: a new adapter then says so.
            CentralState::Unknown => {
                return (StopReason::AdapterError, "Bluetooth is not ready".into());
            }
        }
        state = loop {
            match stream.next().await {
                None => return (StopReason::AdapterError, "the event stream ended".into()),
                Some(CentralEvent::StateUpdate(new)) => break new,
                Some(CentralEvent::ServicesAdvertisement { id, services }) => {
                    hear(radio, &adapter, events, id, &services).await;
                }
                Some(_) => {}
            }
        };
    }
}

/// The identity frames in one advertisement, if it has a usable signal strength.
fn frames(services: &[Uuid], rssi: Option<i16>) -> Vec<(Frame, i16)> {
    let Some(rssi) = rssi.filter(|&r| r != RSSI_UNAVAILABLE) else {
        return Vec::new();
    };
    let found = services.iter().filter_map(|&uuid| Frame::from_uuid(uuid));
    found.map(|frame| (frame, rssi)).collect()
}

/// Turns one fresh advertisement into sightings. The list of known devices is
/// never polled.
async fn hear(
    radio: &Radio,
    adapter: &Adapter,
    events: &UnboundedSender<TransportEvent>,
    id: PeripheralId,
    services: &[Uuid],
) {
    if !services.iter().any(|&u| Frame::from_uuid(u).is_some()) {
        return;
    }
    // The event carries no RSSI. btleplug stores it on the peripheral from the
    // same advertisement, just before raising the event.
    let Ok(peripheral) = adapter.peripheral(&id).await else {
        return;
    };
    let rssi = match peripheral.properties().await {
        Ok(Some(properties)) => properties.rssi,
        _ => None,
    };
    let handle = Handle(id.to_string());
    for (frame, rssi) in frames(services, rssi) {
        locked(&radio.peripherals).insert(handle.clone(), id.clone());
        let _ = events.send(TransportEvent::Sighting(Sighting {
            frame,
            rssi,
            at: Utc::now(),
            handle: handle.clone(),
        }));
    }
}

impl Transport for BleTransport {
    fn events(&mut self) -> Option<UnboundedReceiver<TransportEvent>> {
        self.events.take()
    }

    async fn send_status(&self, handle: &Handle, status: Status) -> Result<(), SendError> {
        let _one_at_a_time = self.radio.connection.lock().await;
        let failed = |what: &str| SendError(what.to_string());
        let adapter = locked(&self.radio.adapter).clone();
        let adapter = adapter.ok_or_else(|| failed("Bluetooth is not available"))?;
        let id = locked(&self.radio.peripherals).get(handle).cloned();
        let id = id.ok_or_else(|| failed("that phone was never heard"))?;
        // Forgotten after a disconnect until heard again; the engine retries.
        let peripheral = adapter
            .peripheral(&id)
            .await
            .map_err(|e| SendError(e.to_string()))?;
        let result = timeout(WRITE_TIMEOUT, write(&peripheral, status))
            .await
            .unwrap_or_else(|_| Err(failed("timed out")));
        // Also after a failure, so the phone is not left connected.
        match timeout(DISCONNECT_TIMEOUT, peripheral.disconnect()).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => eprintln!("could not disconnect: {e}"),
            Err(_) => eprintln!("could not disconnect: timed out"),
        }
        if let Err(error) = &result {
            eprintln!("{error}");
        }
        result
    }
}

/// Connect, discover, write with response.
async fn write(peripheral: &Peripheral, status: Status) -> Result<(), SendError> {
    let during = |what: &str, e: btleplug::Error| SendError(format!("{what}: {e}"));
    peripheral
        .connect()
        .await
        .map_err(|e| during("connect failed", e))?;
    peripheral
        .discover_services()
        .await
        .map_err(|e| during("service discovery failed", e))?;
    let characteristic = peripheral
        .characteristics()
        .into_iter()
        .find(|c| c.service_uuid == STATUS_SERVICE_UUID && c.uuid == STATUS_CHARACTERISTIC_UUID)
        .ok_or_else(|| SendError("the phone does not offer the status characteristic".into()))?;
    peripheral
        .write(&characteristic, &status.to_bytes(), WriteType::WithResponse)
        .await
        .map_err(|e| during("write failed", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_identity_frames_with_a_signal_strength_count() {
        let frame = Frame {
            device_id: [1, 2, 3, 4, 5, 6],
            instance_id: [7, 8, 9, 10],
        };
        let services = [STATUS_SERVICE_UUID, frame.to_uuid()];
        assert_eq!(frames(&services, Some(-60)), [(frame, -60)]);
        assert!(frames(&services, None).is_empty());
        assert!(frames(&services, Some(RSSI_UNAVAILABLE)).is_empty());
        assert!(frames(&[STATUS_SERVICE_UUID], Some(-60)).is_empty());
    }

    #[test]
    fn a_refused_permission_is_told_apart() {
        let denied = btleplug::Error::PermissionDenied;
        assert_eq!(stop_reason(&denied), StopReason::PermissionMissing);
        let other = btleplug::Error::NoAdapterAvailable;
        assert_eq!(stop_reason(&other), StopReason::AdapterError);
    }
}
