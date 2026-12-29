//! Milestone 0 feasibility scanner. See `desktop/README.md`.

mod ble;
mod stats;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write as _;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use btleplug::api::{Central as _, CentralEvent, CentralState, ScanFilter};
use btleplug::platform::{Adapter, PeripheralId};
use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use futures::StreamExt as _;
use tokio::io::{AsyncBufReadExt as _, BufReader};
use tokio::sync::{mpsc, watch};
use tokio::time::{MissedTickBehavior, interval};

use proximity_master::protocol::{self, Status, parse_device_id, to_hex};
use stats::{GapCheck, SourceChange, Sources, Stamp, Track, gap_check, summarise_rssi};

/// How long `mark` collects signal readings.
const MARK_LENGTH: TimeDelta = TimeDelta::seconds(30);
/// A one-second tick arriving this late means the computer slept.
const SLEEP_JUMP: TimeDelta = TimeDelta::seconds(15);

const HELP: &str = "\
Commands (type, then press Return):
  active | conflict | replaced   write that status to the phone
  mark <label>                   record signal strength for 30 s, e.g. mark 1m
  summary                        show gaps and counts so far
  quit                           show the summary and stop (Ctrl-C also works)";

struct Options {
    device: Option<[u8; 6]>,
    log_path: String,
}

fn parse_options(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        device: None,
        log_path: format!("scan-{}.log", Utc::now().format("%Y%m%dT%H%M%SZ")),
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--device" => {
                let value = args.next().ok_or("--device needs a device ID")?;
                options.device = Some(
                    parse_device_id(&value).ok_or("a device ID is 12 lowercase hex characters")?,
                );
            }
            "--log" => options.log_path = args.next().ok_or("--log needs a file name")?,
            _ => return Err(format!("unknown argument: {arg}")),
        }
    }
    Ok(options)
}

/// Writes each line to the screen and to the log file, with a UTC time.
struct Log(File);

impl Log {
    fn line(&mut self, now: DateTime<Utc>, text: &str) {
        let line = format!(
            "{} {text}",
            now.to_rfc3339_opts(SecondsFormat::Millis, true)
        );
        println!("{line}");
        if let Err(error) = writeln!(self.0, "{line}") {
            eprintln!("could not write the log file: {error}");
        }
    }
}

/// (device ID, instance ID)
type PhoneKey = ([u8; 6], [u8; 4]);

fn name((device, instance): PhoneKey) -> String {
    format!("device={} instance={}", to_hex(&device), to_hex(&instance))
}

fn seconds(delta: TimeDelta) -> String {
    format!("{:.1} s", delta.num_milliseconds() as f64 / 1000.0)
}

struct Phone {
    track: Track,
    /// The peripheral heard last, which a status write connects back to.
    peripheral: watch::Sender<PeripheralId>,
    sources: Sources<PeripheralId>,
    last_seen: Stamp,
    /// Set after a status write, until the phone is heard again.
    after_write: Option<(Stamp, &'static str)>,
}

struct Mark {
    label: String,
    until: DateTime<Utc>,
    readings: BTreeMap<PhoneKey, Vec<i16>>,
}

struct Scanner {
    started: Instant,
    phones: BTreeMap<PhoneKey, Phone>,
    mark: Option<Mark>,
    /// Advertisements from any device since the last heartbeat. Only counted,
    /// to show whether the computer's radio was still receiving.
    heard_since_heartbeat: u64,
    sleeps: u32,
}

impl Scanner {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            phones: BTreeMap::new(),
            mark: None,
            heard_since_heartbeat: 0,
            sleeps: 0,
        }
    }

    fn stamp(&self) -> Stamp {
        Stamp {
            wall: Utc::now(),
            uptime: TimeDelta::from_std(self.started.elapsed()).unwrap_or(TimeDelta::MAX),
        }
    }

    fn record(&mut self, log: &mut Log, sighting: ble::Sighting) {
        let stamp = self.stamp();
        let now = stamp.wall;
        let key = (sighting.frame.device_id, sighting.frame.instance_id);
        log.line(now, &format!("{} rssi={} dBm", name(key), sighting.rssi));

        if let Some(phone) = self.phones.get_mut(&key) {
            if let Some(gap) = phone.track.sighting(stamp) {
                log.line(
                    now,
                    &format!("GAP of {} ended for {}", seconds(gap), name(key)),
                );
            }
            if let Some((at, write)) = phone.after_write.take() {
                let waited = seconds(stamp.since(at));
                log.line(now, &format!("first sighting after the {write}: {waited}"));
            }
            let source = sighting.peripheral.clone();
            match phone.sources.heard(source.clone(), stamp) {
                SourceChange::Same => {}
                SourceChange::New => log.line(
                    now,
                    &format!("{} is now heard from peripheral {source}", name(key)),
                ),
                // Once is enough to say; the summary has the count.
                SourceChange::Returned if phone.sources.returns == 1 => log.line(
                    now,
                    &format!(
                        "WARNING: two transmitters are sending {}; stop the other one and repeat",
                        name(key)
                    ),
                ),
                SourceChange::Returned => {}
            }
            phone.peripheral.send_replace(sighting.peripheral);
            phone.last_seen = stamp;
        } else {
            if self.phones.keys().any(|k| k.0 == key.0) {
                log.line(now, "WARNING: this device ID now has a second instance ID");
            }
            let source = sighting.peripheral;
            log.line(
                now,
                &format!("{} is first heard from peripheral {source}", name(key)),
            );
            self.phones.insert(
                key,
                Phone {
                    track: Track::new(stamp),
                    peripheral: watch::Sender::new(source.clone()),
                    sources: Sources::new(source),
                    last_seen: stamp,
                    after_write: None,
                },
            );
        }

        if let Some(mark) = &mut self.mark {
            mark.readings.entry(key).or_default().push(sighting.rssi);
        }
    }

    fn summary(&self, log: &mut Log) {
        let stamp = self.stamp();
        let now = stamp.wall;
        if self.phones.is_empty() {
            log.line(now, "SUMMARY: no valid frames received");
        }
        for (&key, phone) in &self.phones {
            let s = phone.track.summary(stamp);
            log.line(
                now,
                &format!(
                    "SUMMARY {}: observed {:.1} min, {} sightings, longest gap {}, \
                     gaps of 60 s or more: {}, last heard {} ago",
                    name(key),
                    s.observed.num_seconds() as f64 / 60.0,
                    s.count,
                    seconds(s.longest_gap),
                    s.gaps_over_limit,
                    seconds(s.since_last),
                ),
            );
            let verdict = match gap_check(&s, self.sleeps, phone.sources.returns) {
                GapCheck::Met => "met",
                GapCheck::NotMet => "NOT met",
                GapCheck::TooShort => "not shown, the run is shorter than 60 min",
                GapCheck::Invalid => "run not valid, repeat it",
            };
            log.line(now, &format!("GAP CHECK {}: {verdict}", name(key)));
            if phone.sources.returns > 0 {
                log.line(
                    now,
                    &format!(
                        "SUMMARY {}: switched back to an earlier peripheral {} time(s)",
                        name(key),
                        phone.sources.returns
                    ),
                );
            }
        }
        if self.sleeps > 0 {
            let text = format!(
                "SUMMARY: this computer slept {} time(s); gaps from those times are not the phone's",
                self.sleeps
            );
            log.line(now, &text);
        }
    }

    fn heartbeat(&mut self, log: &mut Log) {
        let stamp = self.stamp();
        let now = stamp.wall;
        let mut text = format!(
            "scanner alive: {} advertisement events from all devices since the last check",
            self.heard_since_heartbeat
        );
        for (&key, phone) in &self.phones {
            let s = phone.track.summary(stamp);
            text += &format!(
                "; {} last heard {} ago, longest gap {}",
                name(key),
                seconds(s.since_last),
                seconds(s.longest_gap)
            );
        }
        log.line(now, &text);
        self.heard_since_heartbeat = 0;
    }

    fn finish_mark(&mut self, log: &mut Log, now: DateTime<Utc>) {
        if self.mark.as_ref().is_none_or(|m| now < m.until) {
            return;
        }
        let Some(mark) = self.mark.take() else { return };
        if mark.readings.is_empty() {
            log.line(now, &format!("MARK {}: nothing heard", mark.label));
        }
        for (key, readings) in mark.readings {
            if let Some(r) = summarise_rssi(&readings) {
                log.line(
                    now,
                    &format!(
                        "MARK {} {}: {} readings, min {} / median {:.1} / mean {:.1} / max {} dBm",
                        mark.label,
                        name(key),
                        r.count,
                        r.min,
                        r.median,
                        r.mean,
                        r.max
                    ),
                );
            }
        }
    }

    /// The most recently heard phone, which is the one to connect back to.
    fn latest(&mut self) -> Option<(PhoneKey, &mut Phone)> {
        self.phones
            .iter_mut()
            .max_by_key(|(_, phone)| phone.last_seen.wall)
            .map(|(&key, phone)| (key, phone))
    }
}

struct WriteDone {
    key: PhoneKey,
    status: Status,
    outcome: ble::WriteOutcome,
}

fn start_write(
    scanner: &mut Scanner,
    log: &mut Log,
    adapter: &Adapter,
    status: Status,
    done: &mpsc::Sender<WriteDone>,
) -> bool {
    let stamp = scanner.stamp();
    let now = stamp.wall;
    let Some((key, phone)) = scanner.latest() else {
        log.line(
            now,
            "no phone has been heard yet, so there is nothing to write to",
        );
        return false;
    };
    let age = seconds(stamp.since(phone.last_seen));
    log.line(
        now,
        &format!("writing {status:?} to {} (heard {age} ago)", name(key)),
    );
    let (adapter, peripheral, done) = (adapter.clone(), phone.peripheral.subscribe(), done.clone());
    tokio::spawn(async move {
        let outcome = ble::write_status(&adapter, peripheral, status).await;
        // The receiver only goes away when the program is stopping.
        let _ = done
            .send(WriteDone {
                key,
                status,
                outcome,
            })
            .await;
    });
    true
}

async fn run(options: Options) -> Result<(), String> {
    let file = File::create(&options.log_path)
        .map_err(|e| format!("cannot create {}: {e}", options.log_path))?;
    let mut log = Log(file);

    let adapter = ble::first_adapter().await?;
    let mut events = adapter.events().await.map_err(|e| e.to_string())?;
    let state = adapter.adapter_state().await.map_err(|e| e.to_string())?;
    if state != CentralState::PoweredOn {
        return Err(format!(
            "Bluetooth is not ready ({state:?}). Turn it on, and allow this terminal under \
             System Settings > Privacy & Security > Bluetooth"
        ));
    }
    // An empty filter: every phone has its own UUID, so filtering happens here.
    adapter
        .start_scan(ScanFilter::default())
        .await
        .map_err(|e| format!("could not start scanning: {e}"))?;

    log.line(
        Utc::now(),
        &format!("scan started, logging to {}", options.log_path),
    );
    println!("{HELP}");

    let mut scanner = Scanner::new();
    let mut failure = None;
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut input_open = true;
    let (done_tx, mut done_rx) = mpsc::channel(1);
    let mut writing = false;
    let mut tick = interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut last_tick = Utc::now();
    let mut last_heartbeat = Utc::now();
    let ctrl_c = tokio::signal::ctrl_c();
    tokio::pin!(ctrl_c);

    loop {
        tokio::select! {
            _ = &mut ctrl_c => break,
            event = events.next() => {
                let Some(event) = event else {
                    let message = "the Bluetooth event stream ended";
                    log.line(Utc::now(), &format!("ERROR: {message}"));
                    failure = Some(message.to_string());
                    break;
                };
                match event {
                    CentralEvent::StateUpdate(state) => {
                        log.line(Utc::now(), &format!("Bluetooth state: {state:?}"));
                        if state == CentralState::PoweredOn
                            && let Err(e) = adapter.start_scan(ScanFilter::default()).await
                        {
                            log.line(Utc::now(), &format!("could not restart scanning: {e}"));
                        }
                    }
                    CentralEvent::ServicesAdvertisement { .. } => {
                        scanner.heard_since_heartbeat += 1;
                        for sighting in ble::sightings(&adapter, event).await {
                            if options.device.is_none_or(|d| d == sighting.frame.device_id) {
                                scanner.record(&mut log, sighting);
                            }
                        }
                    }
                    CentralEvent::ManufacturerDataAdvertisement { .. }
                    | CentralEvent::ServiceDataAdvertisement { .. } => {
                        scanner.heard_since_heartbeat += 1;
                    }
                    _ => {}
                }
            }
            line = lines.next_line(), if input_open => {
                let Ok(Some(line)) = line else {
                    // No keyboard, for example when input is redirected. Keep scanning.
                    input_open = false;
                    continue;
                };
                let line = line.trim();
                let status = match line {
                    "active" => Some(Status::Active),
                    "conflict" => Some(Status::Conflict),
                    "replaced" => Some(Status::Replaced),
                    _ => None,
                };
                if let Some(status) = status {
                    if writing {
                        log.line(Utc::now(), "a write is already in progress");
                    } else {
                        writing = start_write(&mut scanner, &mut log, &adapter, status, &done_tx);
                    }
                } else if line == "summary" {
                    scanner.summary(&mut log);
                } else if line == "quit" {
                    break;
                } else if let Some(label) = line.strip_prefix("mark ") {
                    let now = Utc::now();
                    log.line(now, &format!("MARK {label}: recording for 30 s"));
                    scanner.mark = Some(Mark {
                        label: label.to_string(),
                        until: now + MARK_LENGTH,
                        readings: BTreeMap::new(),
                    });
                } else if !line.is_empty() {
                    println!("{HELP}");
                }
            }
            Some(done) = done_rx.recv() => {
                writing = false;
                let stamp = scanner.stamp();
                let now = stamp.wall;
                let status = done.status;
                let write = match done.outcome.result {
                    Ok(()) => {
                        log.line(now, &format!(
                            "status {status:?} written and acknowledged; check the phone's log"));
                        Some("status write")
                    }
                    Err(ble::WriteError::NotSent(e)) => {
                        log.line(now, &format!("status {status:?} NOT sent: {e}"));
                        Some("failed status write")
                    }
                    Err(ble::WriteError::Unconfirmed(e)) => {
                        log.line(now, &format!(
                            "status {status:?} NOT acknowledged, but the phone may have received it; \
                             check its log: {e}"));
                        Some("unconfirmed status write")
                    }
                };
                if let Some(e) = done.outcome.disconnect_error {
                    log.line(now, &format!("WARNING: disconnect failed: {e}"));
                }
                if let (Some(write), Some(phone)) = (write, scanner.phones.get_mut(&done.key)) {
                    phone.after_write = Some((stamp, write));
                }
            }
            _ = tick.tick() => {
                let now = Utc::now();
                if now - last_tick > SLEEP_JUMP {
                    scanner.sleeps += 1;
                    log.line(now, &format!(
                        "WARNING: this computer was asleep or stalled for {}", seconds(now - last_tick)));
                }
                last_tick = now;
                scanner.finish_mark(&mut log, now);
                if now - last_heartbeat >= TimeDelta::seconds(60) {
                    scanner.heartbeat(&mut log);
                    last_heartbeat = now;
                }
            }
        }
    }

    scanner.summary(&mut log);
    let _ = adapter.stop_scan().await;
    log.line(Utc::now(), "scan stopped");
    failure.map_or(Ok(()), Err)
}

#[tokio::main]
async fn main() -> ExitCode {
    let options = match parse_options(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}\nusage: proximity-feasibility [--device <12 hex>] [--log <file>]");
            return ExitCode::from(2);
        }
    };
    let result = run(options).await;
    // A blocked keyboard read would otherwise keep the process alive.
    std::process::exit(match result {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("error: {message}");
            1
        }
    });
}
