//! How sightings reach the engine and statuses reach phones. The real
//! Bluetooth implementation belongs to milestone 4.

#[cfg(any(test, debug_assertions))]
pub mod sim;

use chrono::{DateTime, Utc};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::protocol::{Frame, Status};

/// Opaque value a transport uses to connect back to the phone it heard.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Handle(pub String);

/// One identity frame heard in one fresh advertisement.
#[derive(Debug, Clone)]
pub struct Sighting {
    pub frame: Frame,
    /// Signal strength in dBm.
    pub rssi: i16,
    pub at: DateTime<Utc>,
    pub handle: Handle,
}

#[derive(Debug, Clone)]
pub enum TransportEvent {
    Sighting(Sighting),
    /// Scanning has started, for example after Bluetooth came back.
    ScanningStarted,
    ScanningStopped(StopReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    BluetoothOff,
    PermissionMissing,
    AdapterError,
}

#[derive(Debug, thiserror::Error)]
#[error("could not send the status: {0}")]
pub struct SendError(pub String);

pub trait Transport {
    /// The stream of events. Can be taken once.
    fn events(&mut self) -> Option<UnboundedReceiver<TransportEvent>>;

    /// Connects, writes the status with response and disconnects, within
    /// 10 seconds.
    fn send_status(
        &self,
        handle: &Handle,
        status: Status,
    ) -> impl Future<Output = Result<(), SendError>> + Send;
}
