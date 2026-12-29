//! Spec section 15, items 1 to 13, with the simulator and a fake clock. The
//! frame vectors (item 1) are unit tests in `protocol`.

use chrono::{DateTime, TimeDelta, Utc};
use proximity_master::engine::clock::{Clock as _, FakeClock};
use proximity_master::engine::{Action, Engine, EngineError, Settings, UserState};
use proximity_master::protocol::{Status, parse_device_id};
use proximity_master::store::queries::{AlertKind, VisitFilter, VisitStatus};
use proximity_master::store::{DeviceStatus, Store, format_time};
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
    next_instance: u32,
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
            next_instance: 1,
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
            if let Action::SendStatus {
                device_id,
                instance_id,
                handle,
                status,
                attempt,
            } = action
            {
                let ok = self.sim.send_status(handle, *status).await.is_ok();
                self.engine
                    .status_sent(device_id, instance_id, *status, *attempt, ok);
            }
        }
        self.actions.extend(actions);
    }

    /// Scans a QR code with a new phone.
    fn scan_qr(&mut self, user: &str) -> (Handle, String) {
        let registration = self.engine.start_registration(user).unwrap();
        let id = parse_device_id(&registration.device_id).unwrap();
        self.next_instance += 1;
        let phone = self
            .sim
            .add_phone(id, self.next_instance.to_be_bytes(), -60);
        (phone, registration.device_id)
    }

    async fn register(&mut self, name: &str) -> (String, Handle, String) {
        let user = self.engine.add_user(name).unwrap();
        let (phone, device) = self.scan_qr(&user);
        self.run(1).await;
        (user, phone, device)
    }

    fn silence(&self, phone: &Handle, silent: bool) {
        self.sim.update(phone, |p| p.silent = silent);
    }

    fn signal(&self, phone: &Handle, rssi: i16) {
        self.sim.update(phone, |p| p.rssi = rssi);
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
}

#[tokio::test]
async fn unknown_phones_are_not_stored() {
    let mut w = World::new();
    w.sim.add_phone([9; 6], [1; 4], -40);
    w.run(30).await;
    assert_eq!(w.query("SELECT type FROM events"), ["scan_started"]);
    assert_eq!(w.query("SELECT id FROM devices"), [""; 0]);
    assert!(w.actions.is_empty());
}

#[tokio::test]
async fn registration_completes_on_first_sighting_and_locks_the_instance() {
    let mut w = World::new();
    let user = w.engine.add_user("Ana").unwrap();
    assert_eq!(w.state(&user), UserState::NoPhone);
    let (phone, device) = w.scan_qr(&user);
    w.signal(&phone, -99); // Any strength completes a registration.
    assert_eq!(w.status(&device), Some(DeviceStatus::Pending));
    w.run(1).await;

    let stored = w.engine.store().device(&device).unwrap().unwrap();
    assert_eq!(stored.status, DeviceStatus::Active);
    assert_eq!(stored.instance_id.as_deref(), Some("00000002"));
    assert_eq!(w.events_of(&device), ["registered"]);
    assert_eq!(w.sent(&phone), Some(Status::Active));
    assert!(w.engine.registration().is_none());
    assert!(w.actions.contains(&Action::Registered {
        user_id: user,
        device_id: device
    }));
}

#[tokio::test]
async fn a_timed_out_registration_keeps_the_previous_phone() {
    let mut w = World::new();
    let (user, old_phone, old) = w.register("Ana").await;
    let (new_phone, new) = w.scan_qr(&user);
    w.silence(&new_phone, true);
    w.run(119).await;
    assert_eq!(w.status(&new), Some(DeviceStatus::Pending));
    w.run(1).await;
    assert_eq!(w.status(&new), None);
    assert_eq!(w.status(&old), Some(DeviceStatus::Active));
    assert!(w.actions.contains(&Action::RegistrationExpired {
        user_id: user,
        device_id: new.clone()
    }));
    // The abandoned code is now just an unknown ID.
    w.silence(&new_phone, false);
    w.run(5).await;
    assert_eq!(w.status(&new), None);
    assert_eq!(w.sent(&old_phone), Some(Status::Active));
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

    // Make the last write of the swap fail: nothing of it may remain.
    w.silence(&new_phone, true);
    w.engine
        .store()
        .connection()
        .execute_batch(
            "CREATE TRIGGER fail BEFORE INSERT ON events WHEN NEW.type = 'registered'
             BEGIN SELECT RAISE(ABORT, 'injected'); END;",
        )
        .unwrap();
    w.clock.advance(TimeDelta::seconds(1));
    w.silence(&new_phone, false);
    w.sim.advertise(w.clock.now());
    let Ok(TransportEvent::Sighting(sighting)) = w.events.try_recv() else {
        panic!("expected a sighting");
    };
    assert!(w.engine.sighting(&sighting).is_err());
    assert_eq!(w.status(&old), Some(DeviceStatus::Active));
    assert_eq!(w.status(&new), Some(DeviceStatus::Pending));
    assert_eq!(w.count(&old, "blacklisted"), 0);
    assert_eq!(w.state(&user), UserState::Present);

    w.engine
        .store()
        .connection()
        .execute_batch("DROP TRIGGER fail")
        .unwrap();
    w.run(1).await;
    assert_eq!(w.status(&old), Some(DeviceStatus::Blacklisted));
    assert_eq!(w.status(&new), Some(DeviceStatus::Active));
    assert_eq!(w.count(&old, "blacklisted"), 1);
    assert_eq!(w.count(&new, "registered"), 1);
}

#[tokio::test]
async fn a_second_instance_is_a_conflict_and_stops_logging() {
    let mut w = World::new();
    let (user, phone, device) = w.register("Ana").await;
    w.run(20).await;
    assert_eq!(w.state(&user), UserState::Present);

    let copy = w.sim.duplicate(&phone).unwrap();
    w.run(30).await;
    assert_eq!(w.status(&device), Some(DeviceStatus::Conflict));
    assert_eq!(w.state(&user), UserState::Conflict);
    assert_eq!(w.count(&device, "conflict"), 1);
    assert_eq!(w.sent(&phone), Some(Status::Conflict));
    assert_eq!(w.sent(&copy), Some(Status::Conflict));
    let visits = w.visits(&user);
    assert_eq!(visits.len(), 1);
    assert_eq!(visits[0].2, VisitStatus::Interrupted);

    w.silence(&phone, true);
    w.silence(&copy, true);
    w.run(100).await;
    w.silence(&phone, false);
    w.run(100).await;
    assert_eq!(w.events_of(&device), ["registered", "enter", "conflict"]);
}

#[tokio::test]
async fn a_duplicate_heard_days_later_is_still_a_conflict() {
    let mut w = World::new();
    let (_, phone, device) = w.register("Ana").await;
    w.silence(&phone, true);
    w.run(70).await;
    w.clock.advance(TimeDelta::days(3));
    w.engine = open(&w.folder, &w.clock);
    w.engine.scanning_started().unwrap();
    w.sim.duplicate(&phone).unwrap();
    w.run(10).await;
    assert_eq!(w.status(&device), Some(DeviceStatus::Conflict));
    assert_eq!(w.count(&device, "enter"), 0);
}

#[tokio::test]
async fn a_half_finished_entry_dies_with_a_conflict_or_a_block() {
    let mut w = World::new();
    let (_, phone, device) = w.register("Ana").await;
    w.run(3).await; // A candidate period is under way.
    let copy = w.sim.duplicate(&phone).unwrap();
    w.run(1).await;
    w.silence(&phone, true);
    w.silence(&copy, true);
    w.run(10).await;
    assert_eq!(w.count(&device, "enter"), 0);

    let (user, phone, device) = w.register("Ben").await;
    w.run(3).await;
    w.engine.block(&user).unwrap();
    w.silence(&phone, true);
    w.run(10).await;
    assert_eq!(w.count(&device, "enter"), 0);
}

#[tokio::test]
async fn re_registering_clears_a_conflict() {
    let mut w = World::new();
    let (user, phone, device) = w.register("Ana").await;
    let copy = w.sim.duplicate(&phone).unwrap();
    w.run(2).await;
    w.silence(&copy, true);
    w.silence(&phone, true);
    let (new_phone, _) = w.scan_qr(&user);
    w.run(10).await;
    assert_eq!(w.state(&user), UserState::Present);
    assert_eq!(w.status(&device), Some(DeviceStatus::Blacklisted));
    assert_eq!(w.sent(&new_phone), Some(Status::Active));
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
    w.run(59).await;
    assert_eq!(w.state(&user), UserState::Present);
    w.run(1).await;
    assert_eq!(w.state(&user), UserState::Away);
    assert_eq!(
        w.visits(&user),
        [(1, Some(last_heard), VisitStatus::Complete)]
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
    assert_eq!(visits[0], (1, Some(stopped_at), VisitStatus::Interrupted));
    assert_eq!(visits[1].2, VisitStatus::HereNow);
}

#[tokio::test]
async fn history_continues_across_two_phones() {
    let mut w = World::new();
    let (user, first, _) = w.register("Ana").await;
    w.run(20).await;
    w.silence(&first, true);
    w.run(90).await;
    let (second, _) = w.scan_qr(&user);
    w.run(20).await;
    w.silence(&second, true);
    w.run(90).await;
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
    w.sim.update(&phone, |p| p.unreachable = true);
    w.run(60).await;
    assert_eq!(w.state(&user), UserState::Present);
    assert_eq!(w.count(&device, "enter"), 1);
    let attempts = w
        .actions
        .iter()
        .filter(|a| matches!(a, Action::SendStatus { .. }))
        .count();
    assert_eq!(attempts, 4, "at once, then after 5, 10 and 30 s");

    w.sim.update(&phone, |p| p.unreachable = false);
    w.run(120).await;
    assert_eq!(w.sent(&phone), Some(Status::Active));
}

#[tokio::test]
async fn a_repeated_advertisement_counts_once() {
    let mut w = World::new();
    let (_, phone, device) = w.register("Ana").await;
    w.silence(&phone, true);
    w.run(10).await;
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
    assert!(w.run_failing(70) > 0);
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
    w.run(10).await;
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
        w.clock.advance(TimeDelta::hours(-1));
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
    w.sim.update(&phone, |p| p.unreachable = true);
    w.run(30).await; // A status write is now waiting to retry.
    let other = w.engine.add_user("Ben").unwrap();
    let pending = w.engine.start_registration(&other).unwrap().device_id;
    w.engine.scanning_stopped().unwrap();
    w.run(1).await;
    w.clock.advance(TimeDelta::hours(-1));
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
