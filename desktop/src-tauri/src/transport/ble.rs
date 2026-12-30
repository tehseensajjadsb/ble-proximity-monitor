//! Real Bluetooth, using `btleplug` (spec sections 9, 10 and 13). The radio
//! handling is the one proven by the milestone 0 scanner. Windows scans
//! differently; see `windows_scan`.

#[cfg(windows)]
mod windows_scan;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use btleplug::api::{Central as _, Characteristic, Peripheral as _, WriteType};
use btleplug::platform::{Adapter, Peripheral, PeripheralId};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::{sleep, timeout};
use uuid::Uuid;

use super::{Handle, Offer, PairRead, SendError, StopReason, Transport, TransportEvent};
use crate::protocol::v2::{Frame, PAIR_CHARACTERISTIC_UUID, STATUS_LEN};
use crate::protocol::{STATUS_CHARACTERISTIC_UUID, STATUS_SERVICE_UUID};

// Used only by the scanner that Windows replaces.
#[cfg(not(windows))]
use {
    super::Sighting,
    btleplug::api::{CentralEvent, CentralState, Manager as _, ScanFilter},
    btleplug::platform::Manager,
    chrono::Utc,
    futures::StreamExt as _,
    tokio::time::{Instant, sleep_until},
};

/// Before trying the adapter again after a failure.
const RETRY: Duration = Duration::from_secs(5);
/// Everything done while connected. With the disconnect, at most 10 seconds.
const CONNECTED_TIMEOUT: Duration = Duration::from_secs(8);
const DISCONNECT_TIMEOUT: Duration = Duration::from_secs(2);
#[cfg(not(windows))]
/// `btleplug` keeps every device it hears, not only phones, and each costs some
/// 22 KB. Its list is cleared when it holds as many as the settings allow, or
/// after this long.
const CLEAR_EVERY: Duration = Duration::from_secs(3600);
#[cfg(not(windows))]
/// A clear that has to wait for a status write is tried again this soon.
const CLEAR_LATER: Duration = Duration::from_secs(5);
/// CoreBluetooth reports 127 when it has no signal strength for a packet.
const RSSI_UNAVAILABLE: i16 = 127;

struct Radio {
    max_devices: usize,
    adapter: Mutex<Option<Adapter>>,
    /// Phones heard, to connect back to. In memory only.
    peripherals: Mutex<HashMap<Handle, PeripheralId>>,
    /// One connection at a time.
    connection: tokio::sync::Mutex<()>,
}

impl Radio {
    fn new(max_devices: usize) -> Self {
        Self {
            max_devices,
            adapter: Mutex::default(),
            // Allocated once: it is emptied before it could need more.
            peripherals: Mutex::new(HashMap::with_capacity(max_devices)),
            connection: tokio::sync::Mutex::default(),
        }
    }
}

#[cfg(not(windows))]
/// What has been heard since the device list was last cleared.
struct Heard {
    devices: usize,
    advertisements: u64,
    clear_at: Instant,
}

#[cfg(not(windows))]
impl Heard {
    fn new(now: Instant) -> Self {
        Self {
            devices: 0,
            advertisements: 0,
            clear_at: now + clear_every(),
        }
    }

    fn clear_due(&self, max_devices: usize, now: Instant) -> bool {
        self.devices >= max_devices || now >= self.clear_at
    }
}

#[cfg(not(windows))]
/// Development builds can shorten the hour, to check that scanning survives a
/// clear.
fn clear_every() -> Duration {
    let shortened = std::env::var("PROXIMITY_CLEAR_SECONDS")
        .ok()
        .filter(|_| cfg!(debug_assertions))
        .and_then(|s| s.parse().ok())
        .map(Duration::from_secs);
    shortened.unwrap_or(CLEAR_EVERY)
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
    pub fn new(max_devices: usize) -> (Self, impl Future<Output = ()> + Send + 'static) {
        let radio = Arc::new(Radio::new(max_devices));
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
    let mut last = String::new();
    while !events.is_closed() {
        #[cfg(not(windows))]
        let (reason, error) = scan_once(&radio, &events).await;
        #[cfg(windows)]
        let (reason, error) = windows_scan::scan_once(&radio, &events).await;
        // The same failure every few seconds is written down once.
        if error != last {
            log::warn!("scanning stopped: {error}");
            last = error;
        }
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

#[cfg(not(windows))]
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
    let mut heard = Heard::new(Instant::now());

    loop {
        match state {
            CentralState::PoweredOn => {
                // An empty filter: every phone has its own UUID.
                if let Err(e) = adapter.start_scan(ScanFilter::default()).await {
                    return failed(e);
                }
                log::info!("scanning");
                let _ = events.send(TransportEvent::ScanningStarted);
            }
            CentralState::PoweredOff => {
                log::info!("Bluetooth is off");
                let stopped = TransportEvent::ScanningStopped(StopReason::BluetoothOff);
                let _ = events.send(stopped);
            }
            // Also how a refused permission shows: a new adapter then says so.
            CentralState::Unknown => {
                return (StopReason::AdapterError, "Bluetooth is not ready".into());
            }
        }
        state = loop {
            let now = Instant::now();
            if heard.clear_due(radio.max_devices, now) {
                clear(radio, &adapter, &mut heard).await;
            }
            let event = tokio::select! {
                event = stream.next() => event,
                () = sleep_until(heard.clear_at) => continue,
            };
            match event {
                None => return (StopReason::AdapterError, "the event stream ended".into()),
                Some(CentralEvent::StateUpdate(new)) => break new,
                Some(CentralEvent::DeviceDiscovered(_)) => heard.devices += 1,
                Some(CentralEvent::ServicesAdvertisement { id, services }) => {
                    heard.advertisements += 1;
                    hear(radio, &adapter, events, id, &services).await;
                }
                Some(_) => {}
            }
        };
    }
}

#[cfg(not(windows))]
/// Frees what is kept for every device heard. Phones are found again at their
/// next advertisement.
async fn clear(radio: &Radio, adapter: &Adapter, heard: &mut Heard) {
    // Clearing disconnects, so never during a status write.
    let Ok(_no_write) = radio.connection.try_lock() else {
        // Also when the list is full: it can be a little over for a moment.
        heard.devices = 0;
        heard.clear_at = Instant::now() + CLEAR_LATER;
        return;
    };
    match adapter.clear_peripherals().await {
        Ok(()) => log::info!(
            "cleared the device list: {} devices, {} service advertisements since the last time",
            heard.devices,
            heard.advertisements
        ),
        Err(error) => log::warn!("could not clear the device list: {error}"),
    }
    locked(&radio.peripherals).clear();
    *heard = Heard::new(Instant::now());
}

/// The frames in one advertisement, if it has a usable signal strength.
fn frames(services: &[Uuid], rssi: Option<i16>) -> Vec<(Frame, i16)> {
    let Some(rssi) = rssi.filter(|&r| r != RSSI_UNAVAILABLE) else {
        return Vec::new();
    };
    let found = services.iter().filter_map(|&uuid| Frame::from_uuid(uuid));
    found.map(|frame| (frame, rssi)).collect()
}

#[cfg(not(windows))]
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

/// The one connection there is at a time, to a phone heard before.
struct Link<'a> {
    #[cfg_attr(not(windows), expect(dead_code))]
    adapter: Adapter,
    peripheral: Peripheral,
    _one_at_a_time: tokio::sync::MutexGuard<'a, ()>,
}

impl Radio {
    /// Waits for the connection to be free. [`Link::close`] must follow.
    async fn link(&self, handle: &Handle) -> Result<Link<'_>, SendError> {
        let one_at_a_time = self.connection.lock().await;
        let failed = |what: &str| SendError(what.to_string());
        let adapter = locked(&self.adapter).clone();
        let adapter = adapter.ok_or_else(|| failed("Bluetooth is not available"))?;
        let id = locked(&self.peripherals).get(handle).cloned();
        let id = id.ok_or_else(|| failed("that phone was never heard"))?;
        // Forgotten after a disconnect until heard again; the engine retries.
        #[cfg(not(windows))]
        let found = adapter.peripheral(&id).await;
        // The Windows scanner does not go through `btleplug`, so it is told now.
        #[cfg(windows)]
        let found = adapter.add_peripheral(&id).await;
        let peripheral = found.map_err(|e| SendError(e.to_string()))?;
        Ok(Link {
            adapter,
            peripheral,
            _one_at_a_time: one_at_a_time,
        })
    }
}

impl Link<'_> {
    /// Also after a failure, so the phone is not left connected.
    async fn close(self) {
        match timeout(DISCONNECT_TIMEOUT, self.peripheral.disconnect()).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => log::warn!("could not disconnect: {e}"),
            Err(_) => log::warn!("could not disconnect: timed out"),
        }
        // Or `btleplug` would keep every address a phone has ever had.
        #[cfg(windows)]
        if let Err(e) = self.adapter.clear_peripherals().await {
            log::warn!("could not clear the device list: {e}");
        }
    }
}

impl Transport for BleTransport {
    fn events(&mut self) -> Option<UnboundedReceiver<TransportEvent>> {
        self.events.take()
    }

    async fn send_status(&self, handle: &Handle, value: [u8; STATUS_LEN]) -> Result<(), SendError> {
        let link = self.radio.link(handle).await?;
        let result = in_time(write(&link.peripheral, &value)).await;
        link.close().await;
        result
    }

    async fn pair(&self, handle: &Handle, offer: Offer) -> Result<PairRead, SendError> {
        let link = self.radio.link(handle).await?;
        let result = in_time(exchange(&link.peripheral, &offer)).await;
        link.close().await;
        if let Err(error) = &result {
            log::warn!("the key exchange failed: {error}");
        }
        result
    }
}

async fn in_time<T>(work: impl Future<Output = Result<T, SendError>>) -> Result<T, SendError> {
    timeout(CONNECTED_TIMEOUT, work)
        .await
        .unwrap_or_else(|_| Err(SendError("timed out".into())))
}

fn during(what: &str, e: btleplug::Error) -> SendError {
    SendError(format!("{what}: {e}"))
}

/// Connect, discover and find one of the app's characteristics.
async fn open(peripheral: &Peripheral, uuid: Uuid) -> Result<Characteristic, SendError> {
    // If the time limit is reached, the log shows how far this got.
    let started = std::time::Instant::now();
    let done = |step: &str| log::info!("{step} after {} ms", started.elapsed().as_millis());
    peripheral
        .connect()
        .await
        .map_err(|e| during("connect failed", e))?;
    done("connected");
    peripheral
        .discover_services()
        .await
        .map_err(|e| during("service discovery failed", e))?;
    done("discovered services");
    peripheral
        .characteristics()
        .into_iter()
        .find(|c| c.service_uuid == STATUS_SERVICE_UUID && c.uuid == uuid)
        .ok_or_else(|| SendError("the phone does not offer the characteristic".into()))
}

/// Writes a status, with response.
async fn write(peripheral: &Peripheral, value: &[u8]) -> Result<(), SendError> {
    let characteristic = open(peripheral, STATUS_CHARACTERISTIC_UUID).await?;
    peripheral
        .write(&characteristic, value, WriteType::WithResponse)
        .await
        .map_err(|e| during("write failed", e))?;
    log::info!("status written");
    Ok(())
}

/// Steps 2 to 5 of a registration. The values are longer than a packet; the
/// system reads and writes them in parts.
async fn exchange(peripheral: &Peripheral, offer: &Offer) -> Result<PairRead, SendError> {
    let characteristic = open(peripheral, PAIR_CHARACTERISTIC_UUID).await?;
    let read = async || {
        peripheral
            .read(&characteristic)
            .await
            .map_err(|e| during("read failed", e))
    };
    let commitment: [u8; 32] = read()
        .await?
        .try_into()
        .map_err(|_| SendError("the first value read is not 32 bytes".into()))?;
    let answer = offer
        .answer(&commitment)
        .ok_or_else(|| SendError("the phone does not match its broadcast".into()))?;
    peripheral
        .write(&characteristic, &answer, WriteType::WithResponse)
        .await
        .map_err(|e| during("write failed", e))?;
    let message = read().await?;
    log::info!("keys exchanged");
    Ok(PairRead {
        commitment,
        message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_frames_with_a_signal_strength_count() {
        let frame = Frame {
            kind: crate::protocol::v2::FrameKind::Identity,
            device_id: [1, 2, 3, 4, 5, 6],
            code: [7, 8, 9, 10, 11],
        };
        let services = [STATUS_SERVICE_UUID, frame.to_uuid()];
        assert_eq!(frames(&services, Some(-60)), [(frame, -60)]);
        assert!(frames(&services, None).is_empty());
        assert!(frames(&services, Some(RSSI_UNAVAILABLE)).is_empty());
        assert!(frames(&[STATUS_SERVICE_UUID], Some(-60)).is_empty());
    }

    #[cfg(not(windows))]
    #[test]
    fn the_device_list_is_cleared_when_full_or_old() {
        let now = Instant::now();
        let mut heard = Heard::new(now);
        assert!(!heard.clear_due(100, now));
        assert!(heard.clear_due(100, now + CLEAR_EVERY));
        heard.devices = 100;
        assert!(heard.clear_due(100, now));
    }

    #[test]
    fn a_refused_permission_is_told_apart() {
        let denied = btleplug::Error::PermissionDenied;
        assert_eq!(stop_reason(&denied), StopReason::PermissionMissing);
        let other = btleplug::Error::NoAdapterAvailable;
        assert_eq!(stop_reason(&other), StopReason::AdapterError);
    }
}
