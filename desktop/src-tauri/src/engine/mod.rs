//! Registration, presence, conflicts and the blacklist (spec sections 7 to
//! 10). No Bluetooth and no UI code. Time comes from the injected [`Clock`].
//!
//! Presence and registration change in memory only after the database has
//! saved them, so a failed write leaves the two agreeing. Actions are queued,
//! so an error later in the same call does not lose them.

pub mod clock;
pub mod delivery;
pub mod presence;
pub mod settings;

use std::collections::HashMap;

use chrono::{DateTime, TimeDelta, Utc};

use self::clock::Clock;
use self::delivery::Deliveries;
use self::presence::{Change, Presence};
pub use self::settings::Settings;
use crate::protocol::{self, Status, to_hex};
use crate::store::{Device, DeviceStatus, EventType, Store, StoreError, format_time, parse_time};
use crate::transport::{Handle, Sighting};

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
    /// Deliver a status, then report back with [`Engine::status_sent`].
    SendStatus {
        device_id: String,
        instance_id: String,
        handle: Handle,
        status: Status,
        attempt: u64,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub user_id: String,
    pub device_id: String,
    pub qr_payload: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserState {
    Present,
    Away,
    Conflict,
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
    last_heard: Option<DateTime<Utc>>,
    last_seen_saved: Option<DateTime<Utc>>,
    last_reading: Option<(DateTime<Utc>, String)>,
}

pub struct Engine<C: Clock> {
    store: Store,
    clock: C,
    settings: Settings,
    devices: HashMap<String, DeviceMemory>,
    deliveries: Deliveries,
    /// When an unknown ID was last mentioned in the log.
    unknown_logged: Option<DateTime<Utc>>,
    registration: Option<Registration>,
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
        Ok(std::mem::take(&mut self.actions))
    }

    pub fn sighting(&mut self, sighting: &Sighting) -> Result<Vec<Action>> {
        self.check_clock()?;
        self.expire_registration()?;
        if !self.scanning || (self.clock.now() - sighting.at).abs() > STALE {
            return Ok(std::mem::take(&mut self.actions));
        }
        let device_id = to_hex(&sighting.frame.device_id);
        let instance_id = to_hex(&sighting.frame.instance_id);
        let Some(mut device) = self.store.device(&device_id)? else {
            // Never stored: only registered phones are recorded.
            // Never the ID, and not four times a second.
            let now = self.clock.now();
            if self
                .unknown_logged
                .is_none_or(|at| (now - at).abs() >= UNKNOWN_LOG_EVERY)
            {
                log::debug!("ignoring a frame with an unknown device ID");
                self.unknown_logged = Some(now);
            }
            return Ok(std::mem::take(&mut self.actions));
        };

        let at = sighting.at;
        let memory = self.devices.entry(device_id.clone()).or_default();
        // The RSSI may differ between the two reports of one advertisement.
        let repeat = memory
            .last_reading
            .as_ref()
            .is_some_and(|(t, i)| (at - *t).abs() < REPEAT && *i == instance_id);
        if repeat {
            return Ok(std::mem::take(&mut self.actions));
        }
        memory.last_reading = Some((at, instance_id.clone()));
        let silent_for = memory
            .last_heard
            .or(device.last_seen_at)
            .map(|last| at - last);

        match device.status {
            DeviceStatus::Pending => {
                self.complete_registration(&device, &instance_id)?;
                device.status = DeviceStatus::Active;
                device.instance_id = Some(instance_id.clone());
            }
            DeviceStatus::Active => {
                if device.instance_id.as_deref() != Some(instance_id.as_str()) {
                    let now = self.clock.now();
                    self.store.transaction(|w| {
                        w.set_device_status(&device_id, DeviceStatus::Conflict)?;
                        w.add_event(EventType::Conflict, Some(&device_id), None, now)
                    })?;
                    device.status = DeviceStatus::Conflict;
                    self.forget_presence(&device_id);
                }
            }
            DeviceStatus::Conflict => {}
            DeviceStatus::Blacklisted => {
                let first = !self
                    .store
                    .has_event(&device_id, EventType::BlacklistedSeen)?;
                if first || silent_for.is_none_or(|s| s >= SEEN_AGAIN_AFTER) {
                    self.store.writer().add_event(
                        EventType::BlacklistedSeen,
                        Some(&device_id),
                        None,
                        at,
                    )?;
                }
            }
        }

        self.devices
            .entry(device_id.clone())
            .or_default()
            .last_heard = Some(at);
        self.save_last_seen(&device_id, at)?;
        let settings = self.settings;
        let memory = self.devices.entry(device_id.clone()).or_default();
        // Only an active phone is ever logged. The others keep their readings,
        // for the live view.
        if device.status == DeviceStatus::Active {
            let mut next = memory.presence.clone();
            let changes = next.sighting(at, sighting.rssi, &settings);
            if let Err(error) = self.record(&device_id, &changes) {
                // Keep the reading, but not the change that was not saved.
                if let Some(memory) = self.devices.get_mut(&device_id) {
                    memory.presence.observe(at, sighting.rssi);
                }
                return Err(error);
            }
            if let Some(memory) = self.devices.get_mut(&device_id) {
                memory.presence = next;
            }
        } else {
            memory.presence.observe(at, sighting.rssi);
        }

        let wanted = match device.status {
            DeviceStatus::Active => Status::Active,
            DeviceStatus::Conflict => Status::Conflict,
            DeviceStatus::Blacklisted | DeviceStatus::Pending => Status::Replaced,
        };
        let target = (device_id.clone(), instance_id.clone());
        if let Some(attempt) = self.deliveries.heard(&target, wanted, self.clock.now()) {
            self.actions.push(Action::SendStatus {
                device_id,
                instance_id,
                handle: sighting.handle.clone(),
                status: wanted,
                attempt,
            });
        }
        Ok(std::mem::take(&mut self.actions))
    }

    /// The result of a [`Action::SendStatus`]. Never affects logging.
    pub fn status_sent(
        &mut self,
        device_id: &str,
        instance_id: &str,
        status: Status,
        attempt: u64,
        ok: bool,
    ) {
        let target = (device_id.to_string(), instance_id.to_string());
        self.deliveries
            .finished(&target, status, attempt, ok, self.clock.now());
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
        let now = self.clock.now();
        self.store
            .writer()
            .add_pending_device(&device_id, user_id, now)?;
        let registration = Registration {
            user_id: user_id.to_string(),
            device_id,
            qr_payload: protocol::qr_payload(raw),
            expires_at: now + REGISTRATION_TIME,
        };
        self.registration = Some(registration.clone());
        Ok(registration)
    }

    pub fn cancel_registration(&mut self) -> Result<()> {
        if self.registration.is_some() {
            self.store.writer().delete_pending_devices()?;
            self.registration = None;
        }
        Ok(())
    }

    pub fn registration(&self) -> Option<&Registration> {
        self.registration.as_ref()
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
        Ok(())
    }

    /// One row per user, conflicts first.
    pub fn live(&self) -> Result<Vec<LiveRow>> {
        let now = self.clock.now();
        let mut rows = Vec::new();
        for user in self.store.users()? {
            let device = self.store.live_device(&user.id)?;
            let memory = device.as_ref().and_then(|d| self.devices.get(&d.id));
            let state = match device.as_ref().map(|d| d.status) {
                None => UserState::NoPhone,
                Some(DeviceStatus::Conflict) => UserState::Conflict,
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
        rows.sort_by_key(|row| row.state != UserState::Conflict);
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
            if let Some(registration) = &mut self.registration {
                registration.expires_at = registration.expires_at.min(now + REGISTRATION_TIME);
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

    fn complete_registration(&mut self, device: &Device, instance_id: &str) -> Result<()> {
        let now = self.clock.now();
        let previous = self.store.live_device(&device.user_id)?;
        self.store.transaction(|w| {
            // The old one first: a user may have only one live device.
            if let Some(old) = &previous {
                w.blacklist_device(&old.id, now)?;
                w.add_event(EventType::Blacklisted, Some(&old.id), None, now)?;
            }
            w.activate_device(&device.id, instance_id, now)?;
            w.add_event(EventType::Registered, Some(&device.id), None, now)
        })?;
        if let Some(old) = previous {
            self.forget_presence(&old.id);
        }
        self.registration = None;
        self.actions.push(Action::Registered {
            user_id: device.user_id.clone(),
            device_id: device.id.clone(),
        });
        Ok(())
    }

    fn expire_registration(&mut self) -> Result<()> {
        let now = self.clock.now();
        if let Some(registration) = &self.registration
            && now >= registration.expires_at
        {
            self.store.writer().delete_pending_devices()?;
            self.actions.push(Action::RegistrationExpired {
                user_id: registration.user_id.clone(),
                device_id: registration.device_id.clone(),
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
