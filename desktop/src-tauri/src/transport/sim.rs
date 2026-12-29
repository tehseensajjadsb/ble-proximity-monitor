//! Simulated phones, for tests and for UI work without a phone.

use std::collections::BTreeMap;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::{Handle, SendError, Sighting, Transport, TransportEvent};
use crate::protocol::{Frame, Status};

#[derive(Debug, Clone)]
pub struct SimPhone {
    pub frame: Frame,
    pub rssi: i16,
    pub silent: bool,
    /// Make status writes fail.
    pub unreachable: bool,
    /// The last status written to this phone.
    pub status: Option<Status>,
}

pub struct SimTransport {
    phones: Mutex<BTreeMap<Handle, SimPhone>>,
    next: u32,
    sender: UnboundedSender<TransportEvent>,
    receiver: Option<UnboundedReceiver<TransportEvent>>,
}

impl Default for SimTransport {
    fn default() -> Self {
        let (sender, receiver) = unbounded_channel();
        Self {
            phones: Mutex::default(),
            next: 0,
            sender,
            receiver: Some(receiver),
        }
    }
}

impl SimTransport {
    pub fn add_phone(&mut self, device_id: [u8; 6], instance_id: [u8; 4], rssi: i16) -> Handle {
        self.next += 1;
        let handle = Handle(format!("sim-{}", self.next));
        let phone = SimPhone {
            frame: Frame {
                device_id,
                instance_id,
            },
            rssi,
            silent: false,
            unreachable: false,
            status: None,
        };
        self.lock().insert(handle.clone(), phone);
        handle
    }

    /// Adds a second phone with the same ID and a different instance ID, as
    /// when a QR code is scanned twice.
    pub fn duplicate(&mut self, of: &Handle) -> Option<Handle> {
        let original = self.phone(of)?;
        let instance = u32::from_be_bytes(original.frame.instance_id).wrapping_add(1);
        Some(self.add_phone(
            original.frame.device_id,
            instance.to_be_bytes(),
            original.rssi,
        ))
    }

    pub fn phone(&self, handle: &Handle) -> Option<SimPhone> {
        self.lock().get(handle).cloned()
    }

    pub fn update(&self, handle: &Handle, change: impl FnOnce(&mut SimPhone)) {
        if let Some(phone) = self.lock().get_mut(handle) {
            change(phone);
        }
    }

    /// Emits one sighting for every phone that is not silent.
    pub fn advertise(&self, at: DateTime<Utc>) {
        for (handle, phone) in self.lock().iter().filter(|(_, p)| !p.silent) {
            let sighting = Sighting {
                frame: phone.frame,
                rssi: phone.rssi,
                at,
                handle: handle.clone(),
            };
            // Nobody listening is not an error for a simulator.
            let _ = self.sender.send(TransportEvent::Sighting(sighting));
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<Handle, SimPhone>> {
        self.phones
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Transport for SimTransport {
    fn events(&mut self) -> Option<UnboundedReceiver<TransportEvent>> {
        self.receiver.take()
    }

    fn send_status(
        &self,
        handle: &Handle,
        status: Status,
    ) -> impl Future<Output = Result<(), SendError>> + Send {
        let result = match self.lock().get_mut(handle) {
            Some(phone) if !phone.unreachable => {
                phone.status = Some(status);
                Ok(())
            }
            _ => Err(SendError("the simulated phone is unreachable".into())),
        };
        std::future::ready(result)
    }
}
