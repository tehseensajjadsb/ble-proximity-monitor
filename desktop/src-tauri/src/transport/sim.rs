//! Simulated phones, for tests and for UI work without a phone. Each behaves
//! as spec section 4 says a phone does, and can be made to misbehave.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use chrono::{DateTime, TimeDelta, Utc};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::{Handle, Offer, PairRead, SendError, Sighting, StopReason, Transport, TransportEvent};
use crate::protocol::v2::{self, DeviceId, Frame, FrameKind, KeyPair, Keys, Secret, Status};

/// A scan this recent makes the phone broadcast the new ID.
const NEW_ID_FIRST: TimeDelta = TimeDelta::minutes(3);

/// An ID the phone holds keys for.
#[derive(Debug, Clone)]
pub struct Identity {
    pub id: DeviceId,
    pub keys: Keys,
    last_counter: u32,
    /// A valid `replaced` has been received.
    pub replaced: bool,
}

/// A registration that no `active` has confirmed yet.
struct Attempt {
    id: DeviceId,
    secret: Secret,
    pair: KeyPair,
    r: [u8; 16],
    scanned_at: DateTime<Utc>,
    /// Set at step 7.
    done: Option<(Identity, String)>,
}

#[derive(Default)]
struct Phone {
    current: Option<Identity>,
    attempt: Option<Attempt>,
    /// A copy sends one frame for ever, and cannot be connected to.
    copied: Option<Frame>,
    rssi: i16,
    silent: bool,
    unreachable: bool,
    wrong_code: bool,
    /// How far the phone's clock is from the desktop's, in seconds.
    clock_offset: i64,
    status: Option<Status>,
}

/// What a test or the Simulator screen can see of a phone.
#[derive(Debug, Clone)]
pub struct SimPhone {
    pub device_id: Option<DeviceId>,
    pub rssi: i16,
    pub silent: bool,
    pub wrong_code: bool,
    pub clock_offset: i64,
    pub copy: bool,
    /// The last status the phone accepted.
    pub status: Option<Status>,
    pub check_number: Option<String>,
}

/// What can be changed about a phone.
#[derive(Debug, Clone, Copy, Default)]
pub struct Faults {
    pub silent: bool,
    /// Make connections fail.
    pub unreachable: bool,
    /// Send identity codes with a bit changed.
    pub wrong_code: bool,
    pub clock_offset: i64,
}

pub struct SimTransport {
    phones: Mutex<BTreeMap<Handle, Phone>>,
    next: AtomicU32,
    bluetooth_off: AtomicBool,
    sender: UnboundedSender<TransportEvent>,
    receiver: Option<UnboundedReceiver<TransportEvent>>,
}

impl Default for SimTransport {
    fn default() -> Self {
        let (sender, receiver) = unbounded_channel();
        Self {
            phones: Mutex::default(),
            next: AtomicU32::new(0),
            bluetooth_off: AtomicBool::new(false),
            sender,
            receiver: Some(receiver),
        }
    }
}

fn attempt_from(qr: &str, at: DateTime<Utc>) -> Option<Attempt> {
    let (id, secret) = v2::parse_qr_payload(qr)?;
    let mut r = [0; 16];
    getrandom::fill(&mut r).ok()?;
    Some(Attempt {
        id,
        secret,
        pair: KeyPair::generate().ok()?,
        r,
        scanned_at: at,
        done: None,
    })
}

impl Phone {
    fn identity(&self, identity: &Identity, at: DateTime<Utc>) -> Frame {
        let slot = v2::slot((at + TimeDelta::seconds(self.clock_offset)).timestamp());
        let mut code = v2::identity_code(&identity.keys.adv, identity.id, slot);
        code[0] ^= u8::from(self.wrong_code);
        Frame {
            kind: FrameKind::Identity,
            device_id: identity.id,
            code,
        }
    }

    /// What the phone is broadcasting (spec section 4.5).
    fn frame(&self, at: DateTime<Utc>) -> Option<Frame> {
        if self.copied.is_some() {
            return self.copied;
        }
        let Some(attempt) = &self.attempt else {
            return self.current.as_ref().map(|i| self.identity(i, at));
        };
        let new_first = at - attempt.scanned_at < NEW_ID_FIRST;
        let Some((new, _)) = &attempt.done else {
            // Before step 7 an attempt is dropped after 3 minutes.
            if !new_first {
                return self.current.as_ref().map(|i| self.identity(i, at));
            }
            let commitment = v2::commitment(&attempt.pair.public(), &attempt.r);
            return Some(Frame {
                kind: FrameKind::Pairing,
                device_id: attempt.id,
                code: v2::pairing_code(&commitment),
            });
        };
        let chosen = match &self.current {
            Some(old) if !new_first && !old.replaced => old,
            _ => new,
        };
        Some(self.identity(chosen, at))
    }

    /// Accepts a signed status for either ID, as the phone app does.
    fn receive(&mut self, value: &[u8]) {
        let accept = |identity: &mut Identity| {
            let read = v2::read_status(
                &identity.keys.status,
                identity.id,
                identity.last_counter,
                value,
            );
            read.map(|(status, counter)| {
                identity.last_counter = counter;
                identity.replaced |= status == Status::Replaced;
                status
            })
        };
        if let Some((new, _)) = self.attempt.as_mut().and_then(|a| a.done.as_mut())
            && let Some(status) = accept(new)
        {
            if status == Status::Active {
                self.current = Some(new.clone());
                self.attempt = None;
            }
            self.status = Some(status);
        } else if let Some(status) = self.current.as_mut().and_then(accept) {
            self.status = Some(status);
        }
    }

    /// Steps 2 to 5.
    fn pair(&mut self, offer: &Offer) -> Result<PairRead, SendError> {
        let refused = |why: &str| SendError(why.to_string());
        let attempt = self
            .attempt
            .as_mut()
            .filter(|a| a.id == offer.id)
            .ok_or_else(|| refused("no registration is waiting"))?;
        if attempt.done.is_some() {
            return Err(refused("this attempt was already answered"));
        }
        let commitment = v2::commitment(&attempt.pair.public(), &attempt.r);
        let written = offer
            .answer(&commitment)
            .ok_or_else(|| refused("C does not match the frame"))?;
        let exchanged = v2::read_master_message(&attempt.secret, attempt.id, &commitment, &written)
            .and_then(|master_pub| {
                v2::phone_message(
                    &attempt.pair,
                    &attempt.r,
                    &attempt.secret,
                    attempt.id,
                    &master_pub,
                )
            });
        let Some((message, pairing)) = exchanged else {
            // A wrong tag: reveal nothing, and start again with new keys.
            attempt.pair = KeyPair::generate().map_err(|e| SendError(e.to_string()))?;
            return Err(refused("the desktop's tag is wrong"));
        };
        let identity = Identity {
            id: attempt.id,
            keys: pairing.keys,
            last_counter: 0,
            replaced: false,
        };
        attempt.done = Some((identity, pairing.check_number));
        Ok(PairRead {
            commitment,
            message: message.to_vec(),
        })
    }

    fn view(&self) -> SimPhone {
        let attempt = self.attempt.as_ref();
        SimPhone {
            device_id: self
                .copied
                .map(|f| f.device_id)
                .or(attempt.map(|a| a.id))
                .or(self.current.as_ref().map(|i| i.id)),
            rssi: self.rssi,
            silent: self.silent,
            wrong_code: self.wrong_code,
            clock_offset: self.clock_offset,
            copy: self.copied.is_some(),
            status: self.status,
            check_number: attempt.and_then(|a| a.done.as_ref().map(|(_, n)| n.clone())),
        }
    }
}

impl SimTransport {
    fn insert(&self, phone: Phone) -> Handle {
        let number = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let handle = Handle(format!("sim-{number:05}"));
        self.lock().insert(handle.clone(), phone);
        handle
    }

    /// A new phone that has just scanned this QR code. `None` for a bad code.
    pub fn add_phone(&self, qr: &str, at: DateTime<Utc>, rssi: i16) -> Option<Handle> {
        Some(self.insert(Phone {
            attempt: Some(attempt_from(qr, at)?),
            rssi,
            ..Phone::default()
        }))
    }

    /// A phone already registered with these keys.
    pub fn add_registered(&self, id: DeviceId, keys: Keys, rssi: i16) -> Handle {
        self.insert(Phone {
            current: Some(Identity {
                id,
                keys,
                last_counter: 0,
                replaced: false,
            }),
            rssi,
            ..Phone::default()
        })
    }

    /// An existing phone scans another code, keeping its old ID for now.
    pub fn scan(&self, handle: &Handle, qr: &str, at: DateTime<Utc>) -> bool {
        match (self.lock().get_mut(handle), attempt_from(qr, at)) {
            (Some(phone), Some(attempt)) => {
                phone.attempt = Some(attempt);
                true
            }
            _ => false,
        }
    }

    /// Somebody else's transmitter repeating what a phone is sending now.
    pub fn copy(&self, of: &Handle, at: DateTime<Utc>) -> Option<Handle> {
        let (frame, rssi) = {
            let phones = self.lock();
            let phone = phones.get(of)?;
            (phone.frame(at)?, phone.rssi)
        };
        Some(self.insert(Phone {
            copied: Some(frame),
            rssi,
            ..Phone::default()
        }))
    }

    pub fn phone(&self, handle: &Handle) -> Option<SimPhone> {
        self.lock().get(handle).map(Phone::view)
    }

    pub fn phones(&self) -> Vec<(Handle, SimPhone)> {
        let phones = self.lock();
        phones.iter().map(|(h, p)| (h.clone(), p.view())).collect()
    }

    pub fn set_signal(&self, handle: &Handle, rssi: i16) {
        if let Some(phone) = self.lock().get_mut(handle) {
            phone.rssi = rssi;
        }
    }

    pub fn update(&self, handle: &Handle, change: impl FnOnce(&mut Faults)) {
        if let Some(phone) = self.lock().get_mut(handle) {
            let mut faults = Faults {
                silent: phone.silent,
                unreachable: phone.unreachable,
                wrong_code: phone.wrong_code,
                clock_offset: phone.clock_offset,
            };
            change(&mut faults);
            phone.silent = faults.silent;
            phone.unreachable = faults.unreachable;
            phone.wrong_code = faults.wrong_code;
            phone.clock_offset = faults.clock_offset;
        }
    }

    /// Turns the simulated Bluetooth adapter on or off.
    pub fn set_bluetooth(&self, on: bool) {
        self.bluetooth_off.store(!on, Ordering::Relaxed);
        let event = if on {
            TransportEvent::ScanningStarted
        } else {
            TransportEvent::ScanningStopped(StopReason::BluetoothOff)
        };
        let _ = self.sender.send(event);
    }

    pub fn bluetooth_on(&self) -> bool {
        !self.bluetooth_off.load(Ordering::Relaxed)
    }

    /// Emits one sighting for every phone that is broadcasting.
    pub fn advertise(&self, at: DateTime<Utc>) {
        if !self.bluetooth_on() {
            return;
        }
        for (handle, phone) in self.lock().iter().filter(|(_, p)| !p.silent) {
            let Some(frame) = phone.frame(at) else {
                continue;
            };
            let sighting = Sighting {
                frame,
                rssi: phone.rssi,
                at,
                handle: handle.clone(),
            };
            // Nobody listening is not an error for a simulator.
            let _ = self.sender.send(TransportEvent::Sighting(sighting));
        }
    }

    fn connect<T>(
        &self,
        handle: &Handle,
        work: impl FnOnce(&mut Phone) -> Result<T, SendError>,
    ) -> Result<T, SendError> {
        match self.lock().get_mut(handle) {
            Some(phone) if !phone.unreachable && phone.copied.is_none() => work(phone),
            _ => Err(SendError("the simulated phone is unreachable".into())),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<Handle, Phone>> {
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
        value: [u8; v2::STATUS_LEN],
    ) -> impl Future<Output = Result<(), SendError>> + Send {
        std::future::ready(self.connect(handle, |phone| {
            phone.receive(&value);
            Ok(())
        }))
    }

    fn pair(
        &self,
        handle: &Handle,
        offer: Offer,
    ) -> impl Future<Output = Result<PairRead, SendError>> + Send {
        std::future::ready(self.connect(handle, |phone| phone.pair(&offer)))
    }
}
