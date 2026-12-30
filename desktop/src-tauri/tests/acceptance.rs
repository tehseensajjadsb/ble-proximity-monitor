//! Spec section 15, items 1 to 13, with the simulator and a fake clock. The
//! frame vectors (items 1 and 2) are unit tests in `protocol`.

use chrono::{DateTime, TimeDelta, Utc};
use proximity_master::engine::clock::{Clock as _, FakeClock};
use proximity_master::engine::{Action, Engine, EngineError, Settings, UserState};
use proximity_master::protocol::to_hex;
use proximity_master::protocol::v2::{Keys, Status};
use proximity_master::store::queries::{AlertKind, VisitFilter, VisitStatus};
use proximity_master::store::{DeviceStatus, EventType, Store, format_time};
use proximity_master::transport::sim::SimTransport;
use proximity_master::transport::{Handle, Transport as _, TransportEvent};
use tokio::sync::mpsc::UnboundedReceiver;

struct World {
    folder: tempfile::TempDir,
    clock: FakeClock,
    engine: Engine<FakeClock>,
    sim: SimTransport,
    events: UnboundedReceiver<TransportEvent>,
    actions: Vec<Action>,
}

fn start() -> DateTime<Utc> {
    DateTime::from_timestamp(1_800_000_000, 0).unwrap()
}

fn open(folder: &tempfile::TempDir, clock: &FakeClock) -> Engine<FakeClock> {
    let store = Store::open(&folder.path().join("master.db")).unwrap();
    Engine::new(store, clock.clone()).unwrap()
}

impl World {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let clock = FakeClock::new(start());
        let mut engine = open(&folder, &clock);
        engine.scanning_started().unwrap();
        let mut sim = SimTransport::default();
        let events = sim.events().unwrap();
        Self {
            folder,
            clock,
            engine,
            sim,
            events,
            actions: Vec::new(),
        }
    }

    /// Seconds since the start of the test.
    fn t(&self) -> i64 {
        (self.clock.now() - start()).num_seconds()
    }

    /// Lets time pass one second at a time, as the running app would.
    async fn run(&mut self, seconds: u32) {
        for _ in 0..seconds {
            self.clock.advance(TimeDelta::seconds(1));
            self.sim.advertise(self.clock.now());
            while let Ok(TransportEvent::Sighting(sighting)) = self.events.try_recv() {
                let actions = self.engine.sighting(&sighting).unwrap();
                self.deliver(actions).await;
            }
            let actions = self.engine.tick().unwrap();
            self.deliver(actions).await;
        }
    }

    async fn deliver(&mut self, actions: Vec<Action>) {
        for action in &actions {
            match action {
                Action::SendStatus {
                    device_id,
                    handle,
                    status,
                    value,
                    attempt,
                } => {
                    let ok = self.sim.send_status(handle, *value).await.is_ok();
                    self.engine
                        .status_sent(device_id, *status, *attempt, ok)
                        .unwrap();
                }
                Action::Pair {
                    handle,
                    offer,
                    attempt,
                } => {
                    let read = self.sim.pair(handle, offer.clone()).await.ok();
                    let more = self.engine.paired(*attempt, read).unwrap();
                    self.actions.extend(more);
                }
                _ => {}
            }
        }
        self.actions.extend(actions);
    }

    fn qr(&mut self, user: &str) -> (String, String) {
        let registration = self.engine.start_registration(user).unwrap();
        (registration.qr_payload, registration.device_id)
    }

    /// Scans a QR code with a new phone.
    fn scan_qr(&mut self, user: &str) -> (Handle, String) {
        let (qr, device) = self.qr(user);
        let phone = self.sim.add_phone(&qr, self.clock.now(), -60).unwrap();
        (phone, device)
    }

    /// Both screens show the same number.
    fn check_numbers_match(&self, phone: &Handle) {
        let shown = self.engine.registration().unwrap().check_number.clone();
        assert!(shown.is_some());
        assert_eq!(shown, self.sim.phone(phone).unwrap().check_number);
    }

    /// The key exchange, **Matches**, and the first status.
    async fn matches(&mut self, phone: &Handle) {
        self.run(1).await;
        self.check_numbers_match(phone);
        self.engine.confirm_registration().unwrap();
        self.run(1).await;
    }

    async fn register(&mut self, name: &str) -> (String, Handle, String) {
        let user = self.engine.add_user(name).unwrap();
        let (phone, device) = self.scan_qr(&user);
        self.matches(&phone).await;
        (user, phone, device)
    }

    fn silence(&self, phone: &Handle, silent: bool) {
        self.sim.update(phone, |p| p.silent = silent);
    }

    fn signal(&self, phone: &Handle, rssi: i16) {
        self.sim.set_signal(phone, rssi);
    }

    fn state(&self, user: &str) -> UserState {
        let rows = self.engine.live().unwrap();
        rows.iter().find(|r| r.user_id == user).unwrap().state
    }

    fn status(&self, device: &str) -> Option<DeviceStatus> {
        self.engine
            .store()
            .device(device)
            .unwrap()
            .map(|d| d.status)
    }

    /// Event types in the order they were written, without scan events.
    fn events_of(&self, device: &str) -> Vec<String> {
        self.query(&format!(
            "SELECT type FROM events WHERE device_id = '{device}' ORDER BY rowid"
        ))
    }

    fn query(&self, sql: &str) -> Vec<String> {
        let mut statement = self.engine.store().connection().prepare(sql).unwrap();
        let rows = statement.query_map([], |r| r.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    }

    fn count(&self, device: &str, kind: &str) -> usize {
        self.events_of(device).iter().filter(|k| *k == kind).count()
    }

    /// Visits as (entered, left, status), oldest first, in test seconds.
    fn visits(&self, user: &str) -> Vec<(i64, Option<i64>, VisitStatus)> {
        let filter = VisitFilter {
            user_id: Some(user.to_string()),
            ..VisitFilter::default()
        };
        let mut visits = self.engine.store().visits(&filter, 100, 0).unwrap();
        visits.reverse();
        let seconds = |t: DateTime<Utc>| (t - start()).num_seconds();
        visits
            .iter()
            .map(|v| (seconds(v.entered), v.left.map(seconds), v.status))
            .collect()
    }

    fn sent(&self, phone: &Handle) -> Option<Status> {
        self.sim.phone(phone).unwrap().status
    }

    fn sends(&self) -> usize {
        self.actions
            .iter()
            .filter(|a| matches!(a, Action::SendStatus { .. }))
            .count()
    }
}

#[tokio::test]
async fn unknown_phones_are_not_stored() {
    let mut w = World::new();
    let keys = Keys {
        adv: [1; 32],
        status: [2; 32],
    };
    w.sim.add_registered([9; 6], keys, -40);
    w.run(210).await;
    assert_eq!(w.query("SELECT type FROM events"), ["scan_started"]);
    assert_eq!(w.query("SELECT id FROM devices"), [""; 0]);
    assert!(w.actions.is_empty());
}

#[tokio::test]
async fn a_registration_needs_the_key_exchange_and_matches() {
    let mut w = World::new();
    let user = w.engine.add_user("Ana").unwrap();
    assert_eq!(w.state(&user), UserState::NoPhone);
    assert!(matches!(
        w.engine.confirm_registration(),
        Err(EngineError::NothingToConfirm)
    ));
    let (phone, device) = w.scan_qr(&user);
    w.signal(&phone, -99); // Any strength registers.
    assert!(w.engine.confirm_registration().is_err(), "no answer yet");
    w.run(1).await;
    w.check_numbers_match(&phone);
    w.run(20).await;
    assert_eq!(w.status(&device), Some(DeviceStatus::Pending));
    assert!(w.events_of(&device).is_empty(), "not logged before Matches");
    assert_eq!(w.sent(&phone), None);

    w.engine.confirm_registration().unwrap();
    w.run(1).await;
    let stored = w.engine.store().device(&device).unwrap().unwrap();
    assert_eq!(stored.status, DeviceStatus::Active);
    assert!(stored.keys.is_some());
    assert_eq!(w.events_of(&device), ["registered"]);
    assert_eq!(w.sent(&phone), Some(Status::Active));
    assert!(w.engine.registration().is_none());
    assert!(w.actions.contains(&Action::Registered {
        user_id: user,
        device_id: device
    }));
}

#[tokio::test]
async fn a_wrong_secret_or_a_changed_answer_registers_nothing() {
    let mut w = World::new();
    let user = w.engine.add_user("Ana").unwrap();
    let (qr, device) = w.qr(&user);
    let secret = qr.split(r#""s":""#).nth(1).unwrap()[..32].to_string();
    let wrong = qr.replace(&secret, &"0".repeat(32));
    let phone = w.sim.add_phone(&wrong, w.clock.now(), -60).unwrap();
    w.run(10).await;
    assert!(w.engine.registration().unwrap().check_number.is_none());
    assert!(w.engine.confirm_registration().is_err());
    w.silence(&phone, true);

    // A changed tag: change one byte of what was read.
    let phone = w.sim.add_phone(&qr, w.clock.now(), -60).unwrap();
    w.clock.advance(TimeDelta::seconds(1));
    let sighting = w
        .heard_now()
        .into_iter()
        .find(|s| s.handle == phone)
        .unwrap();
    let actions = w.engine.sighting(&sighting).unwrap();
    let [
        Action::Pair {
            handle,
            offer,
            attempt,
        },
    ] = &actions[..]
    else {
        panic!("expected a key exchange");
    };
    let mut read = w.sim.pair(handle, offer.clone()).await.unwrap();
    read.message[95] ^= 1;
    w.engine.paired(*attempt, Some(read)).unwrap();
    assert!(w.engine.registration().unwrap().check_number.is_none());
    assert_eq!(w.status(&device), Some(DeviceStatus::Pending));
}

#[tokio::test]
async fn does_not_match_and_a_second_phone_register_nothing() {
    let mut w = World::new();
    let user = w.engine.add_user("Ana").unwrap();
    let (qr, device) = w.qr(&user);
    let first = w.sim.add_phone(&qr, w.clock.now(), -60).unwrap();
    let second = w.sim.add_phone(&qr, w.clock.now(), -60).unwrap();
    w.silence(&second, true);
    w.run(1).await;
    let shown = w.engine.registration().unwrap().check_number.clone();
    w.silence(&second, false);
    w.run(20).await;
    assert_eq!(w.engine.registration().unwrap().check_number, shown);
    assert!(w.sim.phone(&second).unwrap().check_number.is_none());
    w.check_numbers_match(&first);

    // Does not match.
    w.engine.cancel_registration().unwrap();
    w.run(20).await;
    assert_eq!(w.status(&device), None);
    assert_eq!(w.state(&user), UserState::NoPhone);
    assert!(w.engine.confirm_registration().is_err());
}

#[tokio::test]
async fn a_timed_out_registration_keeps_the_previous_phone() {
    let mut w = World::new();
    let (user, old_phone, old) = w.register("Ana").await;
    let (new_phone, new) = w.scan_qr(&user);
    w.run(1).await; // Answered, but never confirmed.
    w.run(118).await;
    assert_eq!(w.status(&new), Some(DeviceStatus::Pending));
    w.run(1).await;
    assert_eq!(w.status(&new), None);
    assert_eq!(w.status(&old), Some(DeviceStatus::Active));
    assert!(w.actions.contains(&Action::RegistrationExpired {
        user_id: user,
        device_id: new.clone()
    }));
    assert!(w.engine.confirm_registration().is_err());
    w.run(5).await;
    assert_eq!(w.status(&new), None);
    assert_eq!(w.sent(&old_phone), Some(Status::Active));
    assert!(w.sent(&new_phone).is_none());
}

#[tokio::test]
async fn one_registration_at_a_time_and_cancel_removes_the_row() {
    let mut w = World::new();
    let a = w.engine.add_user("Ana").unwrap();
    let b = w.engine.add_user("Ben").unwrap();
    let first = w.engine.start_registration(&a).unwrap();
    assert!(matches!(
        w.engine.start_registration(&b),
        Err(EngineError::RegistrationInProgress)
    ));
    w.engine.cancel_registration().unwrap();
    assert_eq!(w.status(&first.device_id), None);
    assert!(w.engine.start_registration(&b).is_ok());
}

#[tokio::test]
async fn pending_rows_are_deleted_when_the_app_starts() {
    let mut w = World::new();
    let user = w.engine.add_user("Ana").unwrap();
    let pending = w.engine.start_registration(&user).unwrap().device_id;
    w.engine = open(&w.folder, &w.clock);
    assert_eq!(w.status(&pending), None);
    assert_eq!(w.state(&user), UserState::NoPhone);
}

#[tokio::test]
async fn re_registering_swaps_the_ids_in_one_transaction() {
    let mut w = World::new();
    let (user, old_phone, old) = w.register("Ana").await;
    w.run(10).await;
    let (new_phone, new) = w.scan_qr(&user);
    w.silence(&old_phone, true);
    w.run(1).await;

    // Make the last write of the swap fail: nothing of it may remain.
    w.block_events("registered");
    assert!(w.engine.confirm_registration().is_err());
    assert_eq!(w.status(&old), Some(DeviceStatus::Active));
    assert_eq!(w.status(&new), Some(DeviceStatus::Pending));
    assert_eq!(w.count(&old, "blacklisted"), 0);
    assert_eq!(w.state(&user), UserState::Present);

    w.sql("DROP TRIGGER fail");
    w.engine.confirm_registration().unwrap();
    w.run(1).await;
    assert_eq!(w.status(&old), Some(DeviceStatus::Blacklisted));
    assert_eq!(w.status(&new), Some(DeviceStatus::Active));
    assert_eq!(w.count(&old, "blacklisted"), 1);
    assert_eq!(w.count(&new, "registered"), 1);
    assert_eq!(w.sent(&new_phone), Some(Status::Active));
}

/// The case found in review: the desktop has confirmed, and `active` does not
/// arrive until the phone has gone back to its old ID.
#[tokio::test]
async fn a_confirmed_registration_is_not_lost_when_active_is_late() {
    let mut w = World::new();
    let (user, phone, old) = w.register("Ana").await;
    w.run(10).await;
    let (qr, new) = w.qr(&user);
    assert!(w.sim.scan(&phone, &qr, w.clock.now()));
    w.run(1).await;
    w.sim.update(&phone, |p| p.unreachable = true);
    w.engine.confirm_registration().unwrap();
    w.run(240).await; // On the old ID again after 3 minutes.
    assert_eq!(w.count(&old, "blacklisted_seen"), 1);
    assert_eq!(w.sent(&phone), Some(Status::Active), "the old status");

    w.sim.update(&phone, |p| p.unreachable = false);
    let from = w.actions.len();
    w.run(40).await;
    let sent: Vec<Status> = w.actions[from..]
        .iter()
        .filter_map(|a| match a {
            Action::SendStatus { status, .. } => Some(*status),
            _ => None,
        })
        .collect();
    assert_eq!(sent, [Status::Replaced, Status::Active]);
    assert_eq!(w.sent(&phone), Some(Status::Active));
    assert_eq!(
        w.sim.phone(&phone).unwrap().device_id.map(|id| to_hex(&id)),
        Some(new.clone())
    );
    let stored = w.engine.store().device(&new).unwrap().unwrap();
    assert_eq!(stored.delivered, Some(Status::Active));
}

#[tokio::test]
async fn a_wrong_code_changes_nothing_and_is_reported_at_most_every_10_minutes() {
    let mut w = World::new();
    let (user, phone, device) = w.register("Ana").await;
    w.run(20).await;
    w.silence(&phone, true);
    w.run(200).await; // Away.
    let sends = w.sends();
    let seen = w
        .engine
        .store()
        .device(&device)
        .unwrap()
        .unwrap()
        .last_seen_at;

    w.sim.update(&phone, |p| {
        p.silent = false;
        p.wrong_code = true;
    });
    w.run(60).await;
    assert_eq!(w.count(&device, "invalid_seen"), 0, "not yet a minute");
    w.run(1).await;
    assert_eq!(w.count(&device, "invalid_seen"), 1);
    w.run(590).await;
    assert_eq!(w.count(&device, "invalid_seen"), 1);
    w.run(20).await;
    assert_eq!(w.count(&device, "invalid_seen"), 2);

    assert_eq!(w.state(&user), UserState::Away);
    assert_eq!(w.count(&device, "enter"), 1);
    assert_eq!(w.sends(), sends, "never answered");
    let stored = w.engine.store().device(&device).unwrap().unwrap();
    assert_eq!(stored.last_seen_at, seen);
    let alerts = w.engine.store().alerts(10, 0).unwrap();
    assert!(alerts.iter().all(|a| a.kind == AlertKind::Invalid));
}

#[tokio::test]
async fn a_clock_wrong_at_registration_is_shown_and_logs_nothing() {
    let mut w = World::new();
    let user = w.engine.add_user("Ana").unwrap();
    let (phone, device) = w.scan_qr(&user);
    w.sim.update(&phone, |p| p.clock_offset = -3600);
    w.matches(&phone).await;
    w.run(300).await;
    assert_eq!(w.state(&user), UserState::ClockWrong);
    assert_eq!(w.count(&device, "enter"), 0);
    assert_eq!(w.count(&device, "invalid_seen"), 0);
}

#[tokio::test]
async fn a_clock_that_runs_ahead_is_wrong_and_an_older_slot_is_invalid() {
    let mut w = World::new();
    let (user, phone, device) = w.register("Ana").await;
    w.run(20).await;
    w.silence(&phone, true);
    w.run(200).await;
    w.sim.update(&phone, |p| {
        p.silent = false;
        p.clock_offset = 3600;
    });
    w.run(300).await;
    assert_eq!(w.state(&user), UserState::ClockWrong);
    assert_eq!(w.count(&device, "enter"), 1);
    assert_eq!(w.count(&device, "invalid_seen"), 0);

    // One slot either way is accepted.
    w.sim.update(&phone, |p| p.clock_offset = 900);
    w.run(10).await;
    assert_eq!(w.state(&user), UserState::Present);
    // Then an older slot than that one is not, and is no wrong clock.
    w.silence(&phone, true);
    w.run(200).await;
    w.sim.update(&phone, |p| {
        p.silent = false;
        p.clock_offset = 0;
    });
    w.run(90).await;
    assert_eq!(w.state(&user), UserState::Away);
    assert_eq!(w.count(&device, "enter"), 2);
    assert_eq!(w.count(&device, "invalid_seen"), 1);
}

#[tokio::test]
async fn a_copied_broadcast_stops_working_when_its_code_expires() {
    let mut w = World::new();
    let (user, phone, device) = w.register("Ana").await;
    let copy = w.sim.copy(&phone, w.clock.now()).unwrap();
    w.silence(&phone, true);
    w.run(60).await;
    assert_eq!(w.state(&user), UserState::Present, "the known limit");
    w.run(45 * 60).await;
    assert_ne!(w.state(&user), UserState::Present);
    assert_eq!(w.state(&user), UserState::Away, "no wrong clock");
    assert!(w.count(&device, "invalid_seen") > 0);
    assert_eq!(w.count(&device, "enter"), 1);
    assert_eq!(w.sent(&copy), None);
}

#[tokio::test]
async fn a_blacklisted_phone_is_never_present_and_is_reported_after_10_minutes_of_silence() {
    let mut w = World::new();
    let (user, phone, device) = w.register("Ana").await;
    w.run(20).await;
    w.engine.block(&user).unwrap();
    assert_eq!(w.state(&user), UserState::NoPhone);
    w.run(1200).await;
    assert_eq!(w.sent(&phone), Some(Status::Replaced));
    assert_eq!(w.count(&device, "blacklisted_seen"), 1);
    assert_eq!(w.count(&device, "enter"), 1);
    assert_eq!(w.visits(&user)[0].2, VisitStatus::Interrupted);

    w.silence(&phone, true);
    w.run(598).await;
    w.silence(&phone, false);
    w.run(1).await;
    assert_eq!(
        w.count(&device, "blacklisted_seen"),
        1,
        "not yet 10 minutes"
    );

    w.silence(&phone, true);
    w.run(600).await;
    // A restart does not forget when it was last heard.
    w.engine = open(&w.folder, &w.clock);
    w.engine.scanning_started().unwrap();
    w.silence(&phone, false);
    w.run(1).await;
    assert_eq!(w.count(&device, "blacklisted_seen"), 2);
    let alerts = w.engine.store().alerts(10, 0).unwrap();
    assert!(alerts.iter().all(|a| a.kind == AlertKind::BlacklistedSeen));
    assert_eq!(alerts.len(), 2);
}

#[tokio::test]
async fn hovering_between_the_thresholds_does_not_flicker() {
    let mut w = World::new();
    let (user, phone, device) = w.register("Ana").await;
    w.run(10).await;
    for i in 0..300 {
        w.signal(&phone, if i % 2 == 0 { -71 } else { -79 });
        w.run(1).await;
    }
    assert_eq!(w.state(&user), UserState::Present);
    assert_eq!(w.events_of(&device), ["registered", "enter"]);
}

#[tokio::test]
async fn leave_is_the_last_in_range_sighting() {
    let mut w = World::new();
    let (user, phone, _) = w.register("Ana").await;
    w.run(30).await;
    let last_heard = w.t();
    w.silence(&phone, true);
    w.run(179).await;
    assert_eq!(w.state(&user), UserState::Present);
    w.run(1).await;
    assert_eq!(w.state(&user), UserState::Away);
    assert_eq!(
        w.visits(&user),
        [(2, Some(last_heard), VisitStatus::Complete)]
    );
}

#[tokio::test]
async fn settings_apply_at_once_and_invalid_ones_are_rejected() {
    let mut w = World::new();
    let (user, phone, _) = w.register("Ana").await;
    w.run(30).await;
    for bad in [
        Settings {
            leave_rssi: -70,
            ..Settings::default()
        },
        Settings {
            enter_rssi: -19,
            ..Settings::default()
        },
        Settings {
            enter_seconds: 0,
            ..Settings::default()
        },
        Settings {
            leave_seconds: 3601,
            ..Settings::default()
        },
    ] {
        assert!(matches!(
            w.engine.set_settings(bad),
            Err(EngineError::InvalidSettings(_))
        ));
    }
    assert_eq!(w.engine.settings(), Settings::default());

    let quick = Settings {
        leave_seconds: 10,
        ..Settings::default()
    };
    w.engine.set_settings(quick).unwrap();
    assert_eq!(w.state(&user), UserState::Present, "the visit continues");
    w.silence(&phone, true);
    w.run(10).await;
    assert_eq!(w.state(&user), UserState::Away);
    assert_eq!(open(&w.folder, &w.clock).settings(), quick);
}

#[tokio::test]
async fn sleep_gives_an_interrupted_visit_ending_when_last_alive() {
    let mut w = World::new();
    let (user, _, _) = w.register("Ana").await;
    w.run(34).await;
    let asleep_at = w.t();
    w.clock.advance(TimeDelta::hours(1));
    w.run(10).await;
    let visits = w.visits(&user);
    let (entered, left, status) = visits[0];
    assert_eq!(status, VisitStatus::Interrupted);
    let left = left.unwrap();
    assert!(entered <= left && left <= asleep_at && asleep_at - left <= 10);
    assert_eq!(visits[1].2, VisitStatus::HereNow, "a new visit");
}

#[tokio::test]
async fn a_crash_gives_an_interrupted_visit_ending_when_last_alive() {
    let mut w = World::new();
    let (user, _, _) = w.register("Ana").await;
    // Crash straight after entering, before the 10-second save.
    w.run(6).await;
    let crashed_at = w.t();
    w.clock.advance(TimeDelta::hours(2));
    w.engine = open(&w.folder, &w.clock);
    let (entered, left, status) = w.visits(&user)[0];
    assert_eq!(status, VisitStatus::Interrupted);
    let left = left.unwrap();
    assert!(entered <= left && left <= crashed_at);
}

#[tokio::test]
async fn bluetooth_off_ends_visits_and_nothing_is_logged_until_it_returns() {
    let mut w = World::new();
    let (user, _, device) = w.register("Ana").await;
    w.run(20).await;
    w.engine.scanning_stopped().unwrap();
    let stopped_at = w.t();
    assert_eq!(w.state(&user), UserState::Away);
    w.run(60).await;
    assert_eq!(w.count(&device, "enter"), 1);
    w.engine.scanning_started().unwrap();
    w.run(10).await;
    let visits = w.visits(&user);
    assert_eq!(visits[0], (2, Some(stopped_at), VisitStatus::Interrupted));
    assert_eq!(visits[1].2, VisitStatus::HereNow);
}

#[tokio::test]
async fn history_continues_across_two_phones() {
    let mut w = World::new();
    let (user, first, _) = w.register("Ana").await;
    w.run(20).await;
    w.silence(&first, true);
    w.run(210).await;
    let (second, _) = w.scan_qr(&user);
    w.matches(&second).await;
    w.run(20).await;
    w.silence(&second, true);
    w.run(210).await;
    w.engine.rename_user(&user, "Ana B").unwrap();

    let visits = w.visits(&user);
    assert_eq!(visits.len(), 2);
    assert!(visits.iter().all(|v| v.2 == VisitStatus::Complete));
    assert_eq!(w.engine.store().devices_of(&user).unwrap().len(), 2);

    // Filters and pages, newest first.
    let store = w.engine.store();
    let all = VisitFilter::default();
    let newest = store.visits(&all, 1, 0).unwrap();
    let older = store.visits(&all, 1, 1).unwrap();
    assert!(newest[0].entered > older[0].entered);
    assert_eq!(newest[0].user_name, "Ana B");
    let split = VisitFilter {
        from: Some(newest[0].entered),
        ..VisitFilter::default()
    };
    assert_eq!(store.visits(&split, 10, 0).unwrap(), newest);
    let split = VisitFilter {
        to: Some(newest[0].entered),
        ..VisitFilter::default()
    };
    assert_eq!(store.visits(&split, 10, 0).unwrap(), older);
}

#[tokio::test]
async fn failed_status_writes_never_affect_logging() {
    let mut w = World::new();
    let user = w.engine.add_user("Ana").unwrap();
    let (phone, device) = w.scan_qr(&user);
    w.run(1).await;
    w.engine.confirm_registration().unwrap();
    w.sim.update(&phone, |p| p.unreachable = true);
    w.run(60).await;
    assert_eq!(w.state(&user), UserState::Present);
    assert_eq!(w.count(&device, "enter"), 1);
    assert_eq!(w.sends(), 4, "at once, then after 5, 10 and 30 s");

    w.sim.update(&phone, |p| p.unreachable = false);
    w.run(120).await;
    assert_eq!(w.sent(&phone), Some(Status::Active));
}

#[tokio::test]
async fn a_repeated_advertisement_counts_once() {
    let mut w = World::new();
    let (_, phone, device) = w.register("Ana").await;
    w.silence(&phone, true);
    w.run(40).await;
    w.silence(&phone, false);
    // Two real advertisements, each reported twice.
    for _ in 0..2 {
        w.clock.advance(TimeDelta::seconds(2));
        for _ in 0..2 {
            w.sim.advertise(w.clock.now());
            while let Ok(TransportEvent::Sighting(s)) = w.events.try_recv() {
                w.engine.sighting(&s).unwrap();
            }
        }
        w.engine.tick().unwrap();
    }
    w.silence(&phone, true);
    w.run(3).await;
    assert_eq!(w.count(&device, "enter"), 0, "two readings, not four");
}

impl World {
    fn sql(&self, sql: &str) {
        self.engine.store().connection().execute_batch(sql).unwrap();
    }

    /// One advertisement from every phone, without moving time on.
    fn heard_now(&mut self) -> Vec<proximity_master::transport::Sighting> {
        self.sim.advertise(self.clock.now());
        std::iter::from_fn(|| self.events.try_recv().ok())
            .filter_map(|event| match event {
                TransportEvent::Sighting(s) => Some(s),
                _ => None,
            })
            .collect()
    }

    /// Like `run`, but lets the engine fail.
    fn run_failing(&mut self, seconds: u32) -> usize {
        let mut errors = 0;
        for _ in 0..seconds {
            self.clock.advance(TimeDelta::seconds(1));
            for sighting in self.heard_now() {
                errors += usize::from(self.engine.sighting(&sighting).is_err());
            }
            errors += usize::from(self.engine.tick().is_err());
        }
        errors
    }

    fn block_events(&self, kind: &str) {
        self.sql(&format!(
            "CREATE TRIGGER fail BEFORE INSERT ON events WHEN NEW.type = '{kind}'
             BEGIN SELECT RAISE(ABORT, 'injected'); END;"
        ));
    }
}

#[tokio::test]
async fn an_entry_or_leave_that_is_not_saved_is_tried_again() {
    let mut w = World::new();
    let (user, phone, _) = w.register("Ana").await;
    w.block_events("enter");
    assert!(w.run_failing(20) > 0);
    assert_eq!(w.state(&user), UserState::Away, "nothing was saved");
    w.sql("DROP TRIGGER fail");
    w.run(2).await;
    assert_eq!(w.state(&user), UserState::Present);
    assert_eq!(w.visits(&user).len(), 1);

    let last_heard = w.t();
    w.silence(&phone, true);
    w.block_events("leave");
    assert!(w.run_failing(190) > 0);
    assert_eq!(w.state(&user), UserState::Present, "nothing was saved");
    w.sql("DROP TRIGGER fail");
    w.run(1).await;
    assert_eq!(w.state(&user), UserState::Away);
    assert_eq!(w.visits(&user)[0].1, Some(last_heard));
}

#[tokio::test]
async fn an_error_after_a_registration_does_not_lose_the_news_of_it() {
    let mut w = World::new();
    let user = w.engine.add_user("Ana").unwrap();
    w.scan_qr(&user);
    w.run(1).await;
    w.engine.confirm_registration().unwrap();
    // Fails the save that follows the registration, not the registration.
    w.sql(
        "CREATE TRIGGER fail BEFORE UPDATE OF last_seen_at ON devices
         WHEN OLD.status = 'active' BEGIN SELECT RAISE(ABORT, 'injected'); END;",
    );
    w.clock.advance(TimeDelta::seconds(1));
    let sighting = w.heard_now().remove(0);
    assert!(w.engine.sighting(&sighting).is_err());
    w.sql("DROP TRIGGER fail");
    let actions = w.engine.tick().unwrap();
    assert!(matches!(actions[..], [Action::Registered { .. }]));
}

#[tokio::test]
async fn two_reports_of_one_advertisement_count_once_even_if_rssi_differs() {
    let mut w = World::new();
    let (_, phone, device) = w.register("Ana").await;
    w.silence(&phone, true);
    w.run(40).await;
    w.silence(&phone, false);
    for _ in 0..2 {
        w.clock.advance(TimeDelta::seconds(2));
        for rssi in [-52, -53] {
            w.signal(&phone, rssi);
            for sighting in w.heard_now() {
                w.engine.sighting(&sighting).unwrap();
            }
        }
        w.engine.tick().unwrap();
    }
    w.silence(&phone, true);
    w.run(3).await;
    assert_eq!(w.count(&device, "enter"), 0);
}

#[tokio::test]
async fn sightings_queued_through_a_sleep_are_ignored() {
    let mut w = World::new();
    let (user, _, _) = w.register("Ana").await;
    w.run(20).await;
    let queued = w.heard_now().remove(0);
    w.clock.advance(TimeDelta::hours(1));
    w.engine.sighting(&queued).unwrap();
    let row = &w.engine.live().unwrap()[0];
    assert_eq!(row.user_id, user);
    assert_eq!(row.rssi, None, "the old reading is not used");
}

#[tokio::test]
async fn a_clock_set_back_ends_visits_without_ending_before_they_began() {
    for silent in [true, false] {
        let mut w = World::new();
        let (user, phone, _) = w.register("Ana").await;
        // Set back straight after entering, before the 10-second save.
        w.run(8).await;
        let set_back_at = w.t();
        assert_eq!(w.state(&user), UserState::Present);
        w.silence(&phone, silent);
        w.signal(&phone, -95);
        w.clock.advance(TimeDelta::minutes(-10));
        w.sim.update(&phone, |p| p.clock_offset = 600);
        w.run(10).await;
        assert_eq!(w.state(&user), UserState::Away);
        let visits = w.visits(&user);
        assert_eq!(visits.len(), 1);
        let (entered, left, status) = visits[0];
        assert_eq!(status, VisitStatus::Interrupted);
        assert!(entered <= left.unwrap() && left.unwrap() <= set_back_at);
    }
}

#[tokio::test]
async fn a_clock_set_back_while_bluetooth_is_off_does_not_stall_anything() {
    let mut w = World::new();
    let user = w.engine.add_user("Ana").unwrap();
    let (phone, _) = w.scan_qr(&user);
    w.run(1).await;
    w.engine.confirm_registration().unwrap();
    w.sim.update(&phone, |p| p.unreachable = true);
    w.run(30).await; // A status write is now waiting to retry.
    let other = w.engine.add_user("Ben").unwrap();
    let pending = w.engine.start_registration(&other).unwrap().device_id;
    w.engine.scanning_stopped().unwrap();
    w.run(1).await;
    w.clock.advance(TimeDelta::minutes(-10));
    w.sim.update(&phone, |p| p.clock_offset = 600);
    w.run(1).await;
    w.engine.scanning_started().unwrap();
    w.sim.update(&phone, |p| p.unreachable = false);
    w.run(121).await;
    assert_eq!(w.status(&pending), None, "the registration expired");
    assert_eq!(w.sent(&phone), Some(Status::Active));
}

#[tokio::test]
async fn a_small_clock_correction_changes_nothing() {
    let mut w = World::new();
    let (user, _, _) = w.register("Ana").await;
    w.run(20).await;
    w.clock.advance(TimeDelta::seconds(-4));
    w.run(10).await;
    assert_eq!(w.visits(&user).len(), 1);
    assert_eq!(w.visits(&user)[0].2, VisitStatus::HereNow);
}

#[test]
fn stored_times_are_utc_with_milliseconds() {
    assert_eq!(format_time(start()), "2027-01-15T08:00:00.000Z");
}

#[tokio::test]
async fn a_half_finished_entry_dies_with_a_block() {
    let mut w = World::new();
    let (user, phone, device) = w.register("Ben").await;
    w.run(3).await;
    w.engine.block(&user).unwrap();
    w.silence(&phone, true);
    w.run(10).await;
    assert_eq!(w.count(&device, "enter"), 0);
}

/// Phones put straight into the database, as pairing a thousand is slow.
fn crowd(w: &World, count: u16, delivered: bool) {
    let writer = w.engine.store().writer();
    for i in 0..count {
        let mut id = [0xcc, 0, 0, 0, 0, 0];
        id[4..].copy_from_slice(&i.to_be_bytes());
        let keys = Keys {
            adv: [id[4] ^ id[5]; 32],
            status: [id[5]; 32],
        };
        let hex = to_hex(&id);
        let user = writer.add_user(&hex, start()).unwrap();
        writer.add_pending_device(&hex, &user, start()).unwrap();
        writer.activate_device(&hex, &keys, start()).unwrap();
        if delivered {
            writer.set_delivered(&hex, Status::Active).unwrap();
        }
        w.sim.add_registered(id, keys, -60);
    }
}

#[tokio::test]
async fn a_thousand_phones_cost_no_statuses_after_a_restart_and_little_time() {
    let mut w = World::new();
    crowd(&w, 1000, true);
    w.engine = open(&w.folder, &w.clock);
    w.engine.scanning_started().unwrap();
    let mut slowest = std::time::Duration::ZERO;
    // Long enough to include the second in which all of them enter.
    for _ in 0..10 {
        w.clock.advance(TimeDelta::seconds(1));
        let sightings = w.heard_now();
        assert_eq!(sightings.len(), 1000);
        let began = std::time::Instant::now();
        let mut actions = Vec::new();
        for sighting in &sightings {
            actions.extend(w.engine.sighting(sighting).unwrap());
        }
        actions.extend(w.engine.tick().unwrap());
        slowest = slowest.max(began.elapsed());
        assert!(actions.is_empty(), "{actions:?}");
    }
    println!("slowest second: {slowest:?}");
    assert!(slowest < std::time::Duration::from_secs(1), "{slowest:?}");
    assert_eq!(
        w.query("SELECT type FROM events WHERE type = 'enter'")
            .len(),
        1000
    );
}

#[tokio::test]
async fn a_new_registration_is_told_before_a_thousand_others() {
    let mut w = World::new();
    crowd(&w, 1000, false);
    let user = w.engine.add_user("Ana").unwrap();
    let (phone, device) = w.scan_qr(&user);
    w.run(3).await;
    w.check_numbers_match(&phone);
    w.engine.confirm_registration().unwrap();
    let from = w.actions.len();
    w.run(1).await;
    let first = w.actions[from..].iter().find_map(|a| match a {
        Action::SendStatus { device_id, .. } => Some(device_id.clone()),
        _ => None,
    });
    assert_eq!(first, Some(device));
    assert_eq!(w.sent(&phone), Some(Status::Active));
}

/// Correction E: the desktop sends `active` for the new ID, and the phone has
/// gone back to its old one before it arrives.
#[tokio::test]
async fn a_status_that_arrives_after_the_phone_changed_id_is_taken() {
    let mut w = World::new();
    let (user, phone, old) = w.register("Ana").await;
    w.run(10).await;
    let (qr, new) = w.qr(&user);
    assert!(w.sim.scan(&phone, &qr, w.clock.now()));
    w.run(1).await;
    w.engine.confirm_registration().unwrap();
    // Held back instead of delivered.
    w.clock.advance(TimeDelta::seconds(1));
    let mut actions = Vec::new();
    for sighting in w.heard_now() {
        actions.extend(w.engine.sighting(&sighting).unwrap());
    }
    actions.extend(w.engine.tick().unwrap());
    let id_on_air = |w: &mut World| w.heard_now()[0].frame.device_id;
    assert_eq!(to_hex(&id_on_air(&mut w)), new);

    w.clock.advance(TimeDelta::seconds(240));
    assert_eq!(to_hex(&id_on_air(&mut w)), old);
    w.deliver(actions).await;
    assert_eq!(to_hex(&id_on_air(&mut w)), new);
    assert_eq!(w.sent(&phone), Some(Status::Active));
}

#[tokio::test]
async fn pairing_goes_ahead_of_queued_statuses() {
    let mut w = World::new();
    crowd(&w, 3, false);
    let user = w.engine.add_user("Ana").unwrap();
    let (phone, _) = w.scan_qr(&user);
    w.silence(&phone, true);
    w.clock.advance(TimeDelta::seconds(1));
    let mut first = Vec::new();
    for sighting in w.heard_now() {
        first.extend(w.engine.sighting(&sighting).unwrap());
    }
    assert!(
        matches!(first[..], [Action::SendStatus { .. }]),
        "{first:?}"
    );
    w.silence(&phone, false);
    let pairing = w.heard_now().into_iter().find(|s| s.handle == phone);
    let actions = w.engine.sighting(&pairing.unwrap()).unwrap();
    assert!(matches!(actions[..], [Action::Pair { .. }]));
    // The connection comes free, and no other status takes it.
    w.deliver(first).await;
    assert!(w.engine.tick().unwrap().is_empty());
    w.deliver(actions).await;
    let next = w.engine.tick().unwrap();
    assert!(matches!(next[..], [Action::SendStatus { .. }]), "{next:?}");
}

/// Far more than one request may return, read page by page as History does.
#[tokio::test]
async fn every_visit_of_a_long_history_can_be_reached() {
    let w = World::new();
    crowd(&w, 1000, true);
    let writer = w.engine.store().writer();
    let ids = w.query("SELECT id FROM devices ORDER BY id");
    let database = w.engine.store().connection();
    database.execute_batch("BEGIN").unwrap();
    for round in 0..20 {
        for kind in [EventType::Enter, EventType::Leave] {
            for (i, id) in ids.iter().enumerate() {
                let minute = round * 2 + i64::from(kind == EventType::Leave);
                let at = start() + TimeDelta::minutes(minute) + TimeDelta::milliseconds(i as i64);
                writer.add_event(kind, Some(id), Some(-60), at).unwrap();
            }
        }
    }
    database.execute_batch("COMMIT").unwrap();
    let filter = VisitFilter::default();
    let store = w.engine.store();
    let mut seen = std::collections::HashSet::new();
    for page in 0..400 {
        let visits = store.visits(&filter, 50, page * 50).unwrap();
        assert_eq!(visits.len(), 50, "page {page}");
        seen.extend(visits.into_iter().map(|v| (v.user_id, v.entered)));
    }
    assert_eq!(seen.len(), 20_000);
    assert!(store.visits(&filter, 50, 20_000).unwrap().is_empty());
    let began = std::time::Instant::now();
    store.visits(&filter, 51, 19_950).unwrap();
    println!("oldest page: {:?}", began.elapsed());
}
