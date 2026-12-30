//! Registration, code checks, presence and the blacklist (spec sections 4 and
//! 7 to 10). No Bluetooth and no UI code. Time comes from the injected [`Clock`].
//!
//! Presence and registration change in memory only after the database has
//! saved them, so a failed write leaves the two agreeing. Actions are queued,
//! so an error later in the same call does not lose them.

pub mod clock;
mod codes;
pub mod delivery;
pub mod presence;
pub mod settings;

use std::collections::HashMap;

use chrono::{DateTime, TimeDelta, Utc};

use self::clock::Clock;
use self::codes::{Codes, Verdict};
use self::delivery::Deliveries;
use self::presence::{Change, Presence};
pub use self::settings::Settings;
use crate::protocol::v2::{self, DeviceId, FrameKind, KeyPair, Pairing, Secret, Status};
use crate::protocol::{self, to_hex};
use crate::store::{Device, DeviceStatus, EventType, Store, StoreError, format_time, parse_time};
use crate::transport::{Handle, Offer, PairRead, Sighting};

const REGISTRATION_TIME: TimeDelta = TimeDelta::seconds(120);
/// A wall clock jump longer than this between ticks means the computer slept.
const SLEEP_JUMP: TimeDelta = TimeDelta::seconds(15);
/// A wall clock set back further than this also interrupts scanning.
const BACKWARD_JUMP: TimeDelta = TimeDelta::seconds(5);
/// How often `last_alive_at` and `last_seen_at` are saved.
const SAVE_EVERY: TimeDelta = TimeDelta::seconds(10);
const SEEN_AGAIN_AFTER: TimeDelta = TimeDelta::minutes(10);
/// macOS reports one advertisement twice, a few milliseconds apart. The phone
/// sends one every 250 ms, so anything this close is a repeat.
const REPEAT: TimeDelta = TimeDelta::milliseconds(100);
/// A sighting this far from the present waited in a queue, for example through
/// a sleep or a clock change.
const STALE: TimeDelta = TimeDelta::seconds(10);

/// A pairing connection with no result after this long is taken as failed.
const PAIR_GIVE_UP: TimeDelta = TimeDelta::seconds(30);
/// The least time between two `invalid_seen` events for one device.
const INVALID_AGAIN_AFTER: TimeDelta = TimeDelta::minutes(10);

const UNKNOWN_LOG_EVERY: TimeDelta = TimeDelta::minutes(1);

const LAST_ALIVE: &str = "last_alive_at";

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("another registration is already in progress")]
    RegistrationInProgress,
    #[error("no such user")]
    UnknownUser,
    #[error("this user has no phone")]
    NoPhone,
    #[error("no check number is waiting to be confirmed")]
    NothingToConfirm,
    #[error("a name is required")]
    EmptyName,
    #[error("{0}")]
    InvalidSettings(String),
    #[error("could not generate an ID: {0}")]
    Random(String),
}

pub type Result<T> = std::result::Result<T, EngineError>;

/// Something the caller has to do or show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Write these bytes, then report back with [`Engine::status_sent`].
    SendStatus {
        device_id: String,
        handle: Handle,
        status: Status,
        value: [u8; v2::STATUS_LEN],
        attempt: u64,
    },
    /// Exchange keys, then report back with [`Engine::paired`].
    Pair {
        handle: Handle,
        offer: Offer,
        attempt: u64,
    },
    /// Show the check number.
    CheckNumber {
        user_id: String,
    },
    Registered {
        user_id: String,
        device_id: String,
    },
    RegistrationExpired {
        user_id: String,
        /// Tells this registration from a newer one for the same user.
        device_id: String,
    },
}

#[derive(Clone, PartialEq, Eq)]
pub struct Registration {
    pub user_id: String,
    pub device_id: String,
    /// Holds the secret, so it is shown as a code and never written down.
    pub qr_payload: String,
    pub expires_at: DateTime<Utc>,
    /// Set once a phone has answered: the operator compares it.
    pub check_number: Option<String>,
}

impl std::fmt::Debug for Registration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registration")
            .field("user_id", &self.user_id)
            .field("device_id", &self.device_id)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

/// The one registration under way. Its secrets are only ever in memory.
struct Pending {
    shown: Registration,
    id: DeviceId,
    secret: Secret,
    /// The connection in progress, with the key pair made for it.
    pairing: Option<(u64, DateTime<Utc>, KeyPair)>,
    /// What a phone answered, until the operator decides.
    paired: Option<Pairing>,
}

impl Pending {
    /// A key exchange is under way.
    fn connected(&self, now: DateTime<Utc>) -> bool {
        self.pairing
            .as_ref()
            .is_some_and(|(_, since, _)| now - *since <= PAIR_GIVE_UP)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserState {
    Present,
    Away,
    ClockWrong,
    NoPhone,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveRow {
    pub user_id: String,
    pub name: String,
    pub state: UserState,
    /// Smoothed, in dBm.
    pub rssi: Option<i16>,
    pub last_heard: Option<DateTime<Utc>>,
}

#[derive(Debug, Default)]
struct DeviceMemory {
    presence: Presence,
    codes: Codes,
    last_heard: Option<DateTime<Utc>>,
    last_seen_saved: Option<DateTime<Utc>>,
    last_reading: Option<(DateTime<Utc>, Handle)>,
}

pub struct Engine<C: Clock> {
    store: Store,
    clock: C,
    settings: Settings,
    devices: HashMap<String, DeviceMemory>,
    deliveries: Deliveries,
    /// When an unknown ID was last mentioned in the log.
    unknown_logged: Option<DateTime<Utc>>,
    registration: Option<Pending>,
    pair_attempts: u64,
    scanning: bool,
    /// When scanning stopped, if that could not be saved yet.
    pending_stop: Option<DateTime<Utc>>,
    last_tick: DateTime<Utc>,
    alive_saved: DateTime<Utc>,
    /// Actions not yet handed to the caller.
    actions: Vec<Action>,
}

impl<C: Clock> Engine<C> {
    /// Opens the engine at app start: drops leftover pending registrations and
    /// closes a scan that a crash left open.
    pub fn new(mut store: Store, clock: C) -> Result<Self> {
        let now = clock.now();
        let open_scan = match store.latest_scan_event()? {
            Some((EventType::ScanStarted, started)) => Some(
                store
                    .app_state(LAST_ALIVE)?
                    .map(|t| parse_time(&t))
                    .transpose()
                    .map_err(StoreError::from)?
                    .map_or(started, |alive| alive.max(started)),
            ),
            _ => None,
        };
        store.transaction(|w| {
            w.delete_pending_devices()?;
            if let Some(at) = open_scan {
                w.add_event(EventType::ScanStopped, None, None, at)?;
            }
            Ok(())
        })?;
        let settings = Settings::load(&store)?;
        Ok(Self {
            store,
            clock,
            settings,
            devices: HashMap::new(),
            deliveries: Deliveries::default(),
            unknown_logged: None,
            registration: None,
            pair_attempts: 0,
            scanning: false,
            pending_stop: None,
            last_tick: now,
            alive_saved: now,
            actions: Vec::new(),
        })
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }

    /// Saves all four values together, and applies them at once.
    pub fn set_settings(&mut self, settings: Settings) -> Result<()> {
        settings.validate().map_err(EngineError::InvalidSettings)?;
        settings.save(&mut self.store, self.clock.now())?;
        self.settings = settings;
        Ok(())
    }

    pub fn scanning_started(&mut self) -> Result<()> {
        // Before `last_tick` is reset below.
        self.check_clock()?;
        // The earlier stop has to be written before the new start.
        self.flush_stop()?;
        if self.scanning {
            return Ok(());
        }
        let now = self.clock.now();
        self.store.transaction(|w| {
            w.add_event(EventType::ScanStarted, None, None, now)?;
            w.set_app_state(LAST_ALIVE, &format_time(now))
        })?;
        self.scanning = true;
        self.last_tick = now;
        self.alive_saved = now;
        Ok(())
    }

    /// Quit, Bluetooth off or an adapter error. Nothing more is logged even if
    /// this cannot be saved; saving is then retried by [`Engine::tick`], with
    /// the time scanning really stopped.
    pub fn scanning_stopped(&mut self) -> Result<()> {
        let clock = self.check_clock();
        if self.scanning {
            // It only fails after a sleep or a clock change that it could not
            // record, and then nothing is known since the last sign of life.
            let at = match &clock {
                Ok(()) => self.clock.now(),
                Err(_) => self
                    .store
                    .app_state(LAST_ALIVE)
                    .ok()
                    .flatten()
                    .and_then(|t| parse_time(&t).ok())
                    .unwrap_or(self.last_tick),
            };
            self.scanning = false;
            self.pending_stop = Some(at);
            self.everyone_away();
        }
        self.flush_stop()?;
        clock
    }

    fn flush_stop(&mut self) -> Result<()> {
        if let Some(at) = self.pending_stop {
            self.store
                .writer()
                .add_event(EventType::ScanStopped, None, None, at)?;
            self.pending_stop = None;
        }
        Ok(())
    }

    /// Call once a second.
    pub fn tick(&mut self) -> Result<Vec<Action>> {
        self.check_clock()?;
        let now = self.clock.now();
        self.last_tick = now;
        self.expire_registration()?;
        self.flush_stop()?;
        if !self.scanning {
            return Ok(std::mem::take(&mut self.actions));
        }
        if now - self.alive_saved >= SAVE_EVERY {
            self.save_alive(now)?;
        }
        let ids: Vec<String> = self.devices.keys().cloned().collect();
        for id in ids {
            let Some(memory) = self.devices.get(&id) else {
                continue;
            };
            let mut next = memory.presence.clone();
            if let Some(change) = next.evaluate(now, &self.settings) {
                // If this fails, the next tick tries again.
                self.record(&id, &[change])?;
            }
            if let Some(memory) = self.devices.get_mut(&id) {
                memory.presence = next;
            }
        }
        self.send_next()?;
        Ok(std::mem::take(&mut self.actions))
    }

    pub fn sighting(&mut self, sighting: &Sighting) -> Result<Vec<Action>> {
        self.check_clock()?;
        self.expire_registration()?;
        if !self.scanning || (self.clock.now() - sighting.at).abs() > STALE {
            return Ok(std::mem::take(&mut self.actions));
        }
        match sighting.frame.kind {
            FrameKind::Pairing => self.pairing_frame(sighting),
            FrameKind::Identity => self.identity_frame(sighting)?,
        }
        Ok(std::mem::take(&mut self.actions))
    }

    fn is_pairing(&self, now: DateTime<Utc>) -> bool {
        self.registration.as_ref().is_some_and(|p| p.connected(now))
    }

    /// Step 1 of a registration. Once a phone has answered, no other is heard.
    fn pairing_frame(&mut self, sighting: &Sighting) {
        let now = self.clock.now();
        let Some(pending) = &mut self.registration else {
            return;
        };
        let busy = pending.connected(now);
        if pending.id != sighting.frame.device_id || pending.paired.is_some() || busy {
            return;
        }
        // New keys for every connection.
        let master = match KeyPair::generate() {
            Ok(master) => master,
            Err(error) => {
                log::error!("could not generate a key pair: {error}");
                return;
            }
        };
        self.pair_attempts += 1;
        let offer = Offer {
            id: pending.id,
            secret: pending.secret,
            master_pub: master.public(),
            code: sighting.frame.code,
        };
        pending.pairing = Some((self.pair_attempts, now, master));
        self.actions.push(Action::Pair {
            handle: sighting.handle.clone(),
            offer,
            attempt: self.pair_attempts,
        });
    }

    /// Steps 6 and 7: what was read from the phone, or `None` if that failed.
    /// A wrong answer is dropped and the desktop keeps listening.
    pub fn paired(&mut self, attempt: u64, read: Option<PairRead>) -> Result<Vec<Action>> {
        self.expire_registration()?;
        if let Some(pending) = &mut self.registration
            && pending.pairing.as_ref().is_some_and(|p| p.0 == attempt)
            && let Some((_, _, master)) = pending.pairing.take()
            && let Some(read) = read
        {
            match v2::read_phone_message(
                &master,
                &pending.secret,
                pending.id,
                &read.commitment,
                &read.message,
            ) {
                Some(pairing) => {
                    pending.shown.check_number = Some(pairing.check_number.clone());
                    pending.paired = Some(pairing);
                    self.actions.push(Action::CheckNumber {
                        user_id: pending.shown.user_id.clone(),
                    });
                }
                None => log::warn!("a phone's answer to the registration was wrong"),
            }
        }
        Ok(std::mem::take(&mut self.actions))
    }

    /// **Matches**: activates the new ID and blacklists the old one together.
    pub fn confirm_registration(&mut self) -> Result<()> {
        self.check_clock()?;
        self.expire_registration()?;
        // Or an open visit would seem to last until now.
        self.flush_stop()?;
        let Some(pending) = &self.registration else {
            return Err(EngineError::NothingToConfirm);
        };
        let Some(keys) = pending.paired.as_ref().map(|p| p.keys) else {
            return Err(EngineError::NothingToConfirm);
        };
        let user_id = pending.shown.user_id.clone();
        let device_id = pending.shown.device_id.clone();
        let now = self.clock.now();
        let previous = self.store.live_device(&user_id)?;
        self.store.transaction(|w| {
            // The old one first: a user may have only one live device.
            if let Some(old) = &previous {
                w.blacklist_device(&old.id, now)?;
                w.add_event(EventType::Blacklisted, Some(&old.id), None, now)?;
            }
            w.activate_device(&device_id, &keys, now)?;
            w.add_event(EventType::Registered, Some(&device_id), None, now)
        })?;
        if let Some(old) = previous {
            self.forget_presence(&old.id);
            self.deliveries.forget(&old.id);
        }
        self.registration = None;
        // Handed out by the next tick.
        self.actions.push(Action::Registered { user_id, device_id });
        Ok(())
    }

    fn identity_frame(&mut self, sighting: &Sighting) -> Result<()> {
        let device_id = to_hex(&sighting.frame.device_id);
        let device = self.store.device(&device_id)?;
        // No keys: a pending registration, or a version 1 phone.
        let Some((device, keys)) = device.and_then(|d| d.keys.map(|k| (d, k))) else {
            // Never stored: only registered phones are recorded.
            // Never the ID, and not every second.
            let now = self.clock.now();
            if self
                .unknown_logged
                .is_none_or(|at| (now - at).abs() >= UNKNOWN_LOG_EVERY)
            {
                log::debug!("ignoring a frame with an unknown device ID");
                self.unknown_logged = Some(now);
            }
            return Ok(());
        };

        let at = sighting.at;
        let memory = self.devices.entry(device_id.clone()).or_default();
        // The RSSI may differ between the two reports of one advertisement.
        let repeat = memory
            .last_reading
            .as_ref()
            .is_some_and(|(t, h)| (at - *t).abs() < REPEAT && *h == sighting.handle);
        if repeat {
            return Ok(());
        }
        memory.last_reading = Some((at, sighting.handle.clone()));
        let verdict = memory.codes.check(
            &keys.adv,
            sighting.frame.device_id,
            sighting.frame.code,
            at,
            device.last_slot,
            device.last_seen_at,
        );
        // A wrong code changes no presence, status or history, apart from the
        // alert, and is never answered.
        let slot = match verdict {
            Verdict::Valid { slot } => slot,
            Verdict::Invalid { report: true } => return self.report_invalid(&device_id, at),
            Verdict::Invalid { report: false } | Verdict::ClockWrong => return Ok(()),
        };
        if device.last_slot.is_none_or(|last| slot > last) {
            self.store.writer().set_last_slot(&device_id, slot)?;
        }
        self.heard_valid(&device, sighting)?;
        self.tell(&device, sighting)?;
        self.send_next()
    }

    fn report_invalid(&mut self, device_id: &str, at: DateTime<Utc>) -> Result<()> {
        let last = self
            .store
            .last_event_at(device_id, EventType::InvalidSeen)?;
        if last.is_none_or(|last| (at - last).abs() >= INVALID_AGAIN_AFTER) {
            self.store
                .writer()
                .add_event(EventType::InvalidSeen, Some(device_id), None, at)?;
        }
        Ok(())
    }

    /// Records a frame with a valid code.
    fn heard_valid(&mut self, device: &Device, sighting: &Sighting) -> Result<()> {
        let at = sighting.at;
        let device_id = device.id.as_str();
        let memory = self.devices.entry(device_id.to_string()).or_default();
        let silent_for = memory
            .last_heard
            .or(device.last_seen_at)
            .map(|last| at - last);

        if device.status == DeviceStatus::Blacklisted {
            let first = !self
                .store
                .has_event(device_id, EventType::BlacklistedSeen)?;
            if first || silent_for.is_none_or(|s| s >= SEEN_AGAIN_AFTER) {
                self.store.writer().add_event(
                    EventType::BlacklistedSeen,
                    Some(device_id),
                    None,
                    at,
                )?;
            }
        }

        self.devices
            .entry(device_id.to_string())
            .or_default()
            .last_heard = Some(at);
        self.save_last_seen(device_id, at)?;
        let settings = self.settings;
        let memory = self.devices.entry(device_id.to_string()).or_default();
        // Only an active phone is ever logged. A blacklisted one keeps its
        // readings only.
        if device.status != DeviceStatus::Active {
            memory.presence.observe(at, sighting.rssi);
            return Ok(());
        }
        let mut next = memory.presence.clone();
        let changes = next.sighting(at, sighting.rssi, &settings);
        if let Err(error) = self.record(device_id, &changes) {
            // Keep the reading, but not the change that was not saved.
            if let Some(memory) = self.devices.get_mut(device_id) {
                memory.presence.observe(at, sighting.rssi);
            }
            return Err(error);
        }
        if let Some(memory) = self.devices.get_mut(device_id) {
            memory.presence = next;
        }
        Ok(())
    }

    /// Notes whether this phone still needs to be told its status.
    fn tell(&mut self, device: &Device, sighting: &Sighting) -> Result<()> {
        let wanted = match device.status {
            DeviceStatus::Active => Status::Active,
            DeviceStatus::Blacklisted => Status::Replaced,
            // Neither has keys.
            DeviceStatus::Pending | DeviceStatus::Conflict => return Ok(()),
        };
        if device.delivered == Some(wanted) {
            self.deliveries.forget(&device.id);
            return Ok(());
        }
        // When Matches was chosen, if that is why this phone is waiting. Only
        // looked up as it joins the queue.
        let matched_at = if self.deliveries.is_waiting(&device.id, wanted) {
            None
        } else {
            match (wanted, device.blacklisted_at) {
                (Status::Active, _) => self
                    .store
                    .last_event_at(&device.id, EventType::Registered)?,
                (Status::Replaced, Some(at)) => self
                    .store
                    .replaced_by_registration(&device.user_id, at)?
                    .then_some(at),
                (Status::Replaced, None) => None,
            }
        };
        self.deliveries.heard(
            &device.id,
            wanted,
            &sighting.handle,
            self.clock.now(),
            matched_at,
        );
        Ok(())
    }

    /// Asks for the next status to be sent, if the connection is free.
    fn send_next(&mut self) -> Result<()> {
        // There is one connection at a time, and pairing goes first.
        if self.is_pairing(self.clock.now()) {
            return Ok(());
        }
        let Some(send) = self.deliveries.next(self.clock.now()) else {
            return Ok(());
        };
        let Some((device, keys)) = self
            .store
            .device(&send.device_id)?
            .and_then(|d| d.keys.map(|k| (d, k)))
        else {
            self.deliveries.forget(&send.device_id);
            return Ok(());
        };
        // Saved before it is sent, on every try.
        let counter = self.store.next_status_counter(&device.id)?;
        let id = protocol::parse_device_id(&device.id).ok_or(EngineError::NoPhone)?;
        self.actions.push(Action::SendStatus {
            value: v2::signed_status(&keys.status, id, send.status, counter),
            device_id: send.device_id,
            handle: send.handle,
            status: send.status,
            attempt: send.attempt,
        });
        Ok(())
    }

    /// The result of a [`Action::SendStatus`]. Never affects logging.
    pub fn status_sent(
        &mut self,
        device_id: &str,
        status: Status,
        attempt: u64,
        ok: bool,
    ) -> Result<()> {
        self.deliveries
            .finished(device_id, attempt, ok, self.clock.now());
        if ok {
            self.store.writer().set_delivered(device_id, status)?;
        }
        Ok(())
    }

    pub fn add_user(&mut self, name: &str) -> Result<String> {
        let name = required_name(name)?;
        Ok(self.store.writer().add_user(name, self.clock.now())?)
    }

    pub fn rename_user(&mut self, user_id: &str, name: &str) -> Result<()> {
        let name = required_name(name)?;
        self.require_user(user_id)?;
        Ok(self.store.writer().rename_user(user_id, name)?)
    }

    /// Starts registering or re-registering a user's phone.
    pub fn start_registration(&mut self, user_id: &str) -> Result<Registration> {
        self.expire_registration()?;
        if self.registration.is_some() {
            return Err(EngineError::RegistrationInProgress);
        }
        self.require_user(user_id)?;
        let (raw, device_id) = loop {
            let mut raw = [0u8; 6];
            getrandom::fill(&mut raw).map_err(|e| EngineError::Random(e.to_string()))?;
            let hex = to_hex(&raw);
            if self.store.device(&hex)?.is_none() {
                break (raw, hex);
            }
        };
        let secret = Secret::generate().map_err(|e| EngineError::Random(e.to_string()))?;
        let now = self.clock.now();
        self.store
            .writer()
            .add_pending_device(&device_id, user_id, now)?;
        let shown = Registration {
            user_id: user_id.to_string(),
            device_id,
            qr_payload: v2::qr_payload(raw, &secret),
            expires_at: now + REGISTRATION_TIME,
            check_number: None,
        };
        self.registration = Some(Pending {
            shown: shown.clone(),
            id: raw,
            secret,
            pairing: None,
            paired: None,
        });
        Ok(shown)
    }

    /// Cancel, or **Does not match**: the secret and keys are thrown away.
    pub fn cancel_registration(&mut self) -> Result<()> {
        if self.registration.is_some() {
            self.store.writer().delete_pending_devices()?;
            self.registration = None;
        }
        Ok(())
    }

    pub fn registration(&self) -> Option<&Registration> {
        self.registration.as_ref().map(|p| &p.shown)
    }

    /// "Block now": blacklists the user's current ID, for a lost phone.
    pub fn block(&mut self, user_id: &str) -> Result<()> {
        self.check_clock()?;
        // Or the visit would seem to last until the block.
        self.flush_stop()?;
        let device = self
            .store
            .live_device(user_id)?
            .ok_or(EngineError::NoPhone)?;
        let now = self.clock.now();
        self.store.transaction(|w| {
            w.blacklist_device(&device.id, now)?;
            w.add_event(EventType::Blacklisted, Some(&device.id), None, now)
        })?;
        self.forget_presence(&device.id);
        self.deliveries.forget(&device.id);
        Ok(())
    }

    /// One row per user, wrong clocks first.
    pub fn live(&self) -> Result<Vec<LiveRow>> {
        let now = self.clock.now();
        let mut rows = Vec::new();
        for user in self.store.users()? {
            let device = self.store.live_device(&user.id)?;
            let memory = device.as_ref().and_then(|d| self.devices.get(&d.id));
            let state = match device.as_ref().map(|d| d.status) {
                None => UserState::NoPhone,
                _ if memory.is_some_and(|m| m.codes.clock_is_wrong(now)) => UserState::ClockWrong,
                _ if memory.is_some_and(|m| m.presence.is_present()) => UserState::Present,
                _ => UserState::Away,
            };
            rows.push(LiveRow {
                user_id: user.id,
                name: user.name,
                state,
                rssi: memory
                    .and_then(|m| m.presence.smoothed(now))
                    .map(|r| r.round() as i16),
                last_heard: memory
                    .and_then(|m| m.last_heard)
                    .or(device.and_then(|d| d.last_seen_at)),
            });
        }
        // A stable sort keeps the name order within each group.
        rows.sort_by_key(|row| row.state != UserState::ClockWrong);
        Ok(rows)
    }

    /// Handles a sleep while scanning, and the clock being set back at any
    /// time. While scanning, both write `scan_stopped` and `scan_started`.
    fn check_clock(&mut self) -> Result<()> {
        let now = self.clock.now();
        let passed = now - self.last_tick;
        let set_back = passed < -BACKWARD_JUMP;
        let slept = self.scanning && passed > SLEEP_JUMP;
        if !set_back && !slept {
            return Ok(());
        }
        if self.scanning {
            let alive = self
                .store
                .app_state(LAST_ALIVE)?
                .map(|t| parse_time(&t))
                .transpose()
                .map_err(StoreError::from)?
                .unwrap_or(self.last_tick);
            self.store.transaction(|w| {
                w.add_event(EventType::ScanStopped, None, None, alive)?;
                w.add_event(EventType::ScanStarted, None, None, now)?;
                w.set_app_state(LAST_ALIVE, &format_time(now))
            })?;
        }
        self.last_tick = now;
        self.alive_saved = now;
        if set_back {
            // Everything timed in memory now lies in the future.
            self.devices.clear();
            self.deliveries.clear();
            if let Some(Pending { shown, pairing, .. }) = &mut self.registration {
                shown.expires_at = shown.expires_at.min(now + REGISTRATION_TIME);
                *pairing = None;
            }
        } else {
            self.everyone_away();
        }
        Ok(())
    }

    fn save_alive(&mut self, now: DateTime<Utc>) -> Result<()> {
        self.store
            .writer()
            .set_app_state(LAST_ALIVE, &format_time(now))?;
        self.alive_saved = now;
        Ok(())
    }

    fn save_last_seen(&mut self, device_id: &str, at: DateTime<Utc>) -> Result<()> {
        let memory = self.devices.entry(device_id.to_string()).or_default();
        if memory
            .last_seen_saved
            .is_none_or(|saved| at - saved >= SAVE_EVERY)
        {
            self.store.writer().set_last_seen(device_id, at)?;
            memory.last_seen_saved = Some(at);
        }
        Ok(())
    }

    fn everyone_away(&mut self) {
        for memory in self.devices.values_mut() {
            memory.presence.reset();
        }
    }

    /// Ends presence without a `leave`: the event that caused this ends the
    /// visit.
    fn forget_presence(&mut self, device_id: &str) {
        if let Some(memory) = self.devices.get_mut(device_id) {
            memory.presence.stop();
        }
    }

    /// Saves presence changes together, or none of them.
    fn record(&mut self, device_id: &str, changes: &[Change]) -> Result<()> {
        if changes.is_empty() {
            return Ok(());
        }
        let now = self.clock.now();
        // Saving "alive" with the event means a crash or sleep right after an
        // entry cannot end the visit before it began.
        self.store.transaction(|w| {
            for change in changes {
                let (kind, at, rssi) = match *change {
                    Change::Enter { at, rssi } => (EventType::Enter, at, rssi),
                    Change::Leave { at, rssi } => (EventType::Leave, at, rssi),
                };
                w.add_event(kind, Some(device_id), Some(rssi), at)?;
            }
            w.set_app_state(LAST_ALIVE, &format_time(now))
        })?;
        self.alive_saved = now;
        Ok(())
    }

    fn expire_registration(&mut self) -> Result<()> {
        let now = self.clock.now();
        if let Some(Pending { shown, .. }) = &self.registration
            && now >= shown.expires_at
        {
            self.store.writer().delete_pending_devices()?;
            self.actions.push(Action::RegistrationExpired {
                user_id: shown.user_id.clone(),
                device_id: shown.device_id.clone(),
            });
            self.registration = None;
        }
        Ok(())
    }

    fn require_user(&self, user_id: &str) -> Result<()> {
        if self.store.user_exists(user_id)? {
            Ok(())
        } else {
            Err(EngineError::UnknownUser)
        }
    }
}

fn required_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        Err(EngineError::EmptyName)
    } else {
        Ok(name)
    }
}
