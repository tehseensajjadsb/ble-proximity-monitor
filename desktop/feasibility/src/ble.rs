//! The radio side of the scanner, using `btleplug`.

use std::time::Duration;

use btleplug::api::{Central, CentralEvent, Manager as _, Peripheral as _, WriteType};
use btleplug::platform::{Adapter, Manager, Peripheral, PeripheralId};
use tokio::time::{Instant, sleep, timeout};

use crate::protocol::{Frame, STATUS_CHARACTERISTIC_UUID, STATUS_SERVICE_UUID, Status};

/// The whole status write, split so that disconnecting always gets its share
/// of the 10-second limit.
const WRITE_TIMEOUT: Duration = Duration::from_secs(8);
const DISCONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// CoreBluetooth reports 127 when it has no signal strength for a packet.
const RSSI_UNAVAILABLE: i16 = 127;

pub async fn first_adapter() -> Result<Adapter, String> {
    let manager = Manager::new().await.map_err(|e| e.to_string())?;
    let adapters = manager.adapters().await.map_err(|e| e.to_string())?;
    adapters
        .into_iter()
        .next()
        .ok_or_else(|| "no Bluetooth adapter found".into())
}

/// One valid identity frame from a fresh advertisement.
pub struct Sighting {
    pub frame: Frame,
    pub rssi: i16,
    /// Handle for connecting back.
    pub peripheral: PeripheralId,
}

/// Turns an adapter event into sightings. Only an advertisement event makes
/// one; the list of known devices is never polled.
pub async fn sightings(adapter: &Adapter, event: CentralEvent) -> Vec<Sighting> {
    let CentralEvent::ServicesAdvertisement { id, services } = event else {
        return Vec::new();
    };
    let frames: Vec<Frame> = services.into_iter().filter_map(Frame::from_uuid).collect();
    if frames.is_empty() {
        return Vec::new();
    }
    // The event carries no RSSI. btleplug stores it on the peripheral from the
    // same advertisement, just before raising the event.
    let Ok(peripheral) = adapter.peripheral(&id).await else {
        return Vec::new();
    };
    let rssi = match peripheral.properties().await {
        Ok(Some(properties)) => properties.rssi,
        _ => None,
    };
    let Some(rssi) = rssi.filter(|&r| r != RSSI_UNAVAILABLE) else {
        return Vec::new();
    };
    frames
        .into_iter()
        .map(|frame| Sighting {
            frame,
            rssi,
            peripheral: id.clone(),
        })
        .collect()
}

/// Connect, discover, write with response, disconnect.
pub async fn write_status(
    adapter: &Adapter,
    id: &PeripheralId,
    status: Status,
) -> Result<(), String> {
    let started = Instant::now();
    // btleplug forgets a peripheral when it disconnects, until it is heard
    // again. A write that follows another closely has to wait for that.
    let peripheral = timeout(WRITE_TIMEOUT, async {
        loop {
            if let Ok(peripheral) = adapter.peripheral(id).await {
                break peripheral;
            }
            sleep(Duration::from_millis(200)).await;
        }
    })
    .await
    .map_err(|_| "the phone was not heard again in time".to_string())?;
    let remaining = WRITE_TIMEOUT.saturating_sub(started.elapsed());
    let result = match timeout(remaining, connect_and_write(&peripheral, status)).await {
        Ok(result) => result,
        Err(_) => Err(format!("timed out after {} s", WRITE_TIMEOUT.as_secs())),
    };
    // Also after a failure, so the phone is not left connected.
    let _ = timeout(DISCONNECT_TIMEOUT, peripheral.disconnect()).await;
    result
}

async fn connect_and_write(peripheral: &Peripheral, status: Status) -> Result<(), String> {
    peripheral
        .connect()
        .await
        .map_err(|e| format!("connect failed: {e}"))?;
    peripheral
        .discover_services()
        .await
        .map_err(|e| format!("service discovery failed: {e}"))?;
    let characteristic = peripheral
        .characteristics()
        .into_iter()
        .find(|c| c.service_uuid == STATUS_SERVICE_UUID && c.uuid == STATUS_CHARACTERISTIC_UUID)
        .ok_or("the phone does not offer the status characteristic")?;
    peripheral
        .write(&characteristic, &status.to_bytes(), WriteType::WithResponse)
        .await
        .map_err(|e| format!("write failed: {e}"))
}
