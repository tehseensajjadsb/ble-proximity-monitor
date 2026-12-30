//! How sightings reach the engine, and how phones are connected to.

#[cfg(feature = "app")]
pub mod ble;
#[cfg(any(test, debug_assertions))]
pub mod sim;

use chrono::{DateTime, Utc};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::protocol::v2::{self, DeviceId, Frame, PublicKeyBytes, Secret};

/// Opaque value a transport uses to connect back to the phone it heard.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Handle(pub String);

/// One frame heard in one fresh advertisement.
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
#[error("{0}")]
pub struct SendError(pub String);

/// What a transport needs to carry out steps 2 to 5 of a registration.
#[derive(Clone, PartialEq, Eq)]
pub struct Offer {
    pub id: DeviceId,
    pub secret: Secret,
    pub master_pub: PublicKeyBytes,
    /// The code of the pairing frame that was heard.
    pub code: [u8; 5],
}

impl Offer {
    /// Step 3: what to write, once `C` has been read. `None` if `C` is not the
    /// one the pairing frame promised.
    pub fn answer(&self, commitment: &[u8; 32]) -> Option<[u8; v2::MASTER_MESSAGE_LEN]> {
        v2::matches(&v2::pairing_code(commitment), &self.code)
            .then(|| v2::master_message(&self.secret, self.id, commitment, &self.master_pub))
    }
}

/// Never shows the secret.
impl std::fmt::Debug for Offer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Offer(..)")
    }
}

/// What was read from the phone, for the engine to check.
#[derive(Clone)]
pub struct PairRead {
    pub commitment: [u8; 32],
    pub message: Vec<u8>,
}

pub trait Transport {
    /// The stream of events. Can be taken once.
    fn events(&mut self) -> Option<UnboundedReceiver<TransportEvent>>;

    /// Connects, writes the status with response and disconnects, within
    /// 10 seconds.
    fn send_status(
        &self,
        handle: &Handle,
        value: [u8; v2::STATUS_LEN],
    ) -> impl Future<Output = Result<(), SendError>> + Send;

    /// Connects, reads `C`, writes the desktop's key, reads the phone's and
    /// disconnects.
    fn pair(
        &self,
        handle: &Handle,
        offer: Offer,
    ) -> impl Future<Output = Result<PairRead, SendError>> + Send;
}
