//! The radio side of the scanner, using `btleplug`.

use std::time::Duration;

use btleplug::api::{Central, CentralEvent, Manager as _, Peripheral as _, WriteType};
use btleplug::platform::{Adapter, Manager, Peripheral, PeripheralId};
use tokio::sync::watch;
use tokio::time::{Instant, sleep, timeout};

use proximity_master::protocol::{Frame, STATUS_CHARACTERISTIC_UUID, STATUS_SERVICE_UUID, Status};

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

#[derive(Debug)]
pub enum WriteError {
    /// The value was never sent.
    NotSent(String),
    /// It was not acknowledged, but the phone may have received it.
    Unconfirmed(String),
}

pub struct WriteOutcome {
    pub result: Result<(), WriteError>,
    pub disconnect_error: Option<String>,
}

/// Looks up whichever peripheral was heard last, until one is found. The phone
/// can come back under a new one while this waits.
async fn find_latest<I, T, F>(latest: &watch::Receiver<I>, lookup: impl Fn(I) -> F) -> T
where
    I: Clone,
    F: Future<Output = Option<T>>,
{
    loop {
        let id = latest.borrow().clone();
        if let Some(found) = lookup(id).await {
            return found;
        }
        sleep(Duration::from_millis(200)).await;
    }
}

/// Connect, discover, write with response, disconnect.
pub async fn write_status(
    adapter: &Adapter,
    latest: watch::Receiver<PeripheralId>,
    status: Status,
) -> WriteOutcome {
    let started = Instant::now();
    // btleplug forgets a peripheral when it disconnects, until it is heard
    // again. A write that follows another closely has to wait for that.
    let lookup = |id: PeripheralId| {
        let adapter = adapter.clone();
        async move { adapter.peripheral(&id).await.ok() }
    };
    let Ok(peripheral) = timeout(WRITE_TIMEOUT, find_latest(&latest, lookup)).await else {
        return WriteOutcome {
            result: Err(WriteError::NotSent(
                "the phone was not heard again in time".into(),
            )),
            disconnect_error: None,
        };
    };
    let remaining = WRITE_TIMEOUT.saturating_sub(started.elapsed());
    let result = match timeout(remaining, connect_and_write(&peripheral, status)).await {
        Ok(result) => result,
        Err(_) => Err(WriteError::Unconfirmed(format!(
            "timed out after {} s",
            WRITE_TIMEOUT.as_secs()
        ))),
    };
    // Also after a failure, so the phone is not left connected.
    let disconnect_error = match timeout(DISCONNECT_TIMEOUT, peripheral.disconnect()).await {
        Ok(Ok(())) => None,
        Ok(Err(e)) => Some(e.to_string()),
        Err(_) => Some("timed out".into()),
    };
    WriteOutcome {
        result,
        disconnect_error,
    }
}

async fn connect_and_write(peripheral: &Peripheral, status: Status) -> Result<(), WriteError> {
    let not_sent = |what: &str, e: btleplug::Error| WriteError::NotSent(format!("{what}: {e}"));
    peripheral
        .connect()
        .await
        .map_err(|e| not_sent("connect failed", e))?;
    peripheral
        .discover_services()
        .await
        .map_err(|e| not_sent("service discovery failed", e))?;
    let characteristic = peripheral
        .characteristics()
        .into_iter()
        .find(|c| c.service_uuid == STATUS_SERVICE_UUID && c.uuid == STATUS_CHARACTERISTIC_UUID)
        .ok_or_else(|| {
            WriteError::NotSent("the phone does not offer the status characteristic".into())
        })?;
    peripheral
        .write(&characteristic, &status.to_bytes(), WriteType::WithResponse)
        .await
        .map_err(|e| WriteError::Unconfirmed(format!("write failed: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn waiting_follows_the_phone_to_a_new_peripheral() {
        let (sender, latest) = watch::channel(1);
        let found = timeout(Duration::from_secs(2), async {
            tokio::join!(
                find_latest(&latest, |id| async move { (id == 2).then_some(id) }),
                async {
                    sleep(Duration::from_millis(50)).await;
                    sender.send_replace(2);
                }
            )
            .0
        })
        .await;
        assert_eq!(found.ok(), Some(2));
    }
}
