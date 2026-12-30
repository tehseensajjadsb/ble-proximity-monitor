//! The engine together with what the screens need to know about its health.
//! No Tauri code, so that it can be tested.

use chrono::{DateTime, TimeDelta, Utc};

use crate::engine::clock::Clock;
use crate::engine::{Action, Engine, Result};
use crate::protocol::v2::Status;
use crate::transport::{PairRead, StopReason, TransportEvent};

/// How long an error stays on screen after it last happened. A save that keeps
/// failing is retried every second or so, which renews it.
const ERROR_SHOWN: TimeDelta = TimeDelta::seconds(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanState {
    Scanning,
    BluetoothOff,
    PermissionMissing,
    AdapterError,
    Stopped,
}

impl ScanState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scanning => "scanning",
            Self::BluetoothOff => "bluetoothOff",
            Self::PermissionMissing => "permissionMissing",
            Self::AdapterError => "adapterError",
            Self::Stopped => "stopped",
        }
    }
}

pub struct Runtime<C: Clock> {
    pub engine: Engine<C>,
    scan: ScanState,
    /// Scanning began but could not be recorded, so it is tried again.
    start_pending: bool,
    error: Option<(DateTime<Utc>, String)>,
}

impl<C: Clock> Runtime<C> {
    pub fn new(engine: Engine<C>) -> Self {
        Self {
            engine,
            scan: ScanState::Stopped,
            start_pending: false,
            error: None,
        }
    }

    pub fn scan(&self) -> ScanState {
        self.scan
    }

    /// The last thing that went wrong, if it was recent.
    pub fn error(&self, now: DateTime<Utc>) -> Option<&str> {
        self.error
            .as_ref()
            .filter(|(at, _)| now - *at < ERROR_SHOWN)
            .map(|(_, message)| message.as_str())
    }

    pub fn on_event(&mut self, event: TransportEvent, now: DateTime<Utc>) -> Vec<Action> {
        let result = match event {
            TransportEvent::Sighting(sighting) => self.engine.sighting(&sighting),
            TransportEvent::ScanningStarted => {
                self.start_pending = true;
                self.start_scanning().map(|()| Vec::new())
            }
            TransportEvent::ScanningStopped(reason) => {
                self.start_pending = false;
                self.scan = match reason {
                    StopReason::BluetoothOff => ScanState::BluetoothOff,
                    StopReason::PermissionMissing => ScanState::PermissionMissing,
                    StopReason::AdapterError => ScanState::AdapterError,
                };
                self.engine.scanning_stopped().map(|()| Vec::new())
            }
        };
        self.keep(result, now)
    }

    /// The result of a status write.
    pub fn status_sent(
        &mut self,
        device_id: &str,
        status: Status,
        attempt: u64,
        ok: bool,
        now: DateTime<Utc>,
    ) {
        let saved = self.engine.status_sent(device_id, status, attempt, ok);
        self.keep(saved.map(|()| Vec::new()), now);
    }

    /// The result of a pairing connection.
    pub fn paired(
        &mut self,
        attempt: u64,
        read: Option<PairRead>,
        now: DateTime<Utc>,
    ) -> Vec<Action> {
        let result = self.engine.paired(attempt, read);
        self.keep(result, now)
    }

    /// Call once a second.
    pub fn tick(&mut self, now: DateTime<Utc>) -> Vec<Action> {
        if self.start_pending {
            let started = self.start_scanning().map(|()| Vec::new());
            self.keep(started, now);
        }
        let result = self.engine.tick();
        self.keep(result, now)
    }

    /// The app is quitting: records that scanning stopped. If that fails, the
    /// next start treats it like a crash.
    pub fn shutdown(&mut self, now: DateTime<Utc>) {
        self.start_pending = false;
        self.scan = ScanState::Stopped;
        let stopped = self.engine.scanning_stopped().map(|()| Vec::new());
        self.keep(stopped, now);
    }

    fn start_scanning(&mut self) -> Result<()> {
        self.engine.scanning_started()?;
        self.scan = ScanState::Scanning;
        self.start_pending = false;
        Ok(())
    }

    fn keep(&mut self, result: Result<Vec<Action>>, now: DateTime<Utc>) -> Vec<Action> {
        match result {
            Ok(actions) => actions,
            Err(error) => {
                let message = error.to_string();
                // A failure that repeats every second is written down once.
                if self.error(now) != Some(message.as_str()) {
                    log::error!("engine error: {message}");
                }
                self.error = Some((now, message));
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::clock::FakeClock;
    use crate::store::Store;

    fn world() -> (Runtime<FakeClock>, FakeClock, DateTime<Utc>) {
        let start = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let clock = FakeClock::new(start);
        let engine = Engine::new(Store::open_in_memory().unwrap(), clock.clone()).unwrap();
        (Runtime::new(engine), clock, start)
    }

    fn sql(runtime: &Runtime<FakeClock>, sql: &str) {
        runtime
            .engine
            .store()
            .connection()
            .execute_batch(sql)
            .unwrap();
    }

    const FAIL: &str = "CREATE TRIGGER fail BEFORE INSERT ON events
                        BEGIN SELECT RAISE(ABORT, 'disk full'); END;";

    /// Scan events as (type, seconds after the start), in the order written.
    fn scan_events(runtime: &Runtime<FakeClock>, start: DateTime<Utc>) -> Vec<(String, i64)> {
        let mut statement = runtime
            .engine
            .store()
            .connection()
            .prepare("SELECT type, at FROM events ORDER BY rowid")
            .unwrap();
        let rows = statement
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .unwrap();
        rows.map(|row| {
            let (kind, at) = row.unwrap();
            (
                kind,
                (crate::store::parse_time(&at).unwrap() - start).num_seconds(),
            )
        })
        .collect()
    }

    #[test]
    fn a_failed_scan_start_is_shown_and_tried_again() {
        let (mut runtime, _, start) = world();
        sql(&runtime, FAIL);
        runtime.on_event(TransportEvent::ScanningStarted, start);
        assert_eq!(runtime.scan(), ScanState::Stopped);
        assert!(runtime.error(start).unwrap().contains("disk full"));

        sql(&runtime, "DROP TRIGGER fail");
        runtime.tick(start);
        assert_eq!(runtime.scan(), ScanState::Scanning);
        assert!(runtime.error(start + ERROR_SHOWN).is_none(), "it clears");
    }

    #[test]
    fn a_failed_scan_stop_is_saved_later_with_the_time_it_happened() {
        let (mut runtime, clock, start) = world();
        runtime.on_event(TransportEvent::ScanningStarted, start);
        clock.advance(TimeDelta::seconds(5));
        sql(&runtime, FAIL);
        let off = TransportEvent::ScanningStopped(StopReason::BluetoothOff);
        runtime.on_event(off, clock.now());
        assert_eq!(runtime.scan(), ScanState::BluetoothOff);
        assert!(runtime.error(clock.now()).is_some());
        clock.advance(TimeDelta::seconds(8));
        runtime.tick(clock.now());

        sql(&runtime, "DROP TRIGGER fail");
        clock.advance(TimeDelta::seconds(1));
        runtime.tick(clock.now());
        runtime.tick(clock.now());
        assert_eq!(
            scan_events(&runtime, start),
            [("scan_started".into(), 0), ("scan_stopped".into(), 5)]
        );
    }

    #[test]
    fn an_unsaved_stop_is_written_before_the_next_start() {
        let (mut runtime, clock, start) = world();
        runtime.on_event(TransportEvent::ScanningStarted, start);
        clock.advance(TimeDelta::seconds(5));
        sql(&runtime, FAIL);
        let off = TransportEvent::ScanningStopped(StopReason::AdapterError);
        runtime.on_event(off, clock.now());
        sql(&runtime, "DROP TRIGGER fail");
        clock.advance(TimeDelta::seconds(2));
        runtime.on_event(TransportEvent::ScanningStarted, clock.now());
        assert_eq!(
            scan_events(&runtime, start),
            [
                ("scan_started".into(), 0),
                ("scan_stopped".into(), 5),
                ("scan_started".into(), 7)
            ]
        );
    }

    #[test]
    fn a_stop_after_an_unrecorded_sleep_leaves_the_sleep_out() {
        let (mut runtime, clock, start) = world();
        runtime.on_event(TransportEvent::ScanningStarted, start);
        clock.advance(TimeDelta::seconds(12));
        runtime.tick(clock.now());
        clock.advance(TimeDelta::hours(1));
        sql(&runtime, FAIL);
        let off = TransportEvent::ScanningStopped(StopReason::BluetoothOff);
        runtime.on_event(off, clock.now());
        sql(&runtime, "DROP TRIGGER fail");
        runtime.tick(clock.now());
        assert_eq!(
            scan_events(&runtime, start),
            [("scan_started".into(), 0), ("scan_stopped".into(), 12)]
        );
    }

    #[test]
    fn quitting_records_that_scanning_stopped_once() {
        let (mut runtime, clock, start) = world();
        runtime.on_event(TransportEvent::ScanningStarted, start);
        clock.advance(TimeDelta::seconds(3));
        runtime.shutdown(clock.now());
        runtime.shutdown(clock.now());
        assert_eq!(
            scan_events(&runtime, start),
            [("scan_started".into(), 0), ("scan_stopped".into(), 3)]
        );
    }
}
