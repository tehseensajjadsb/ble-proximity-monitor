//! Which phone to tell its status next (spec sections 4.6 and 10). What has
//! been delivered is in the database; only the retries are kept here.

use std::collections::HashMap;

use chrono::{DateTime, TimeDelta, Utc};

use crate::protocol::v2::Status;
use crate::transport::Handle;

const QUICK_RETRY_SECONDS: [i64; 3] = [5, 10, 30];
const SLOW_RETRY: TimeDelta = TimeDelta::minutes(10);
const AFTER_MATCHES_RETRY: TimeDelta = TimeDelta::seconds(30);
/// How long after Matches both IDs are tried often.
pub const AFTER_MATCHES: TimeDelta = TimeDelta::minutes(10);
/// A send answers a valid frame, so the phone must have been heard this lately.
const HEARD_LATELY: TimeDelta = TimeDelta::seconds(15);
/// A send with no result after this long is taken as failed.
const GIVE_UP: TimeDelta = TimeDelta::seconds(25);

#[derive(Debug)]
struct Waiting {
    wanted: Status,
    handle: Handle,
    heard_at: DateTime<Utc>,
    since: DateTime<Utc>,
    /// When the operator chose Matches, for the two IDs that concerns.
    matched_at: Option<DateTime<Utc>>,
    failures: usize,
    retry_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
struct InFlight {
    attempt: u64,
    device_id: String,
    since: DateTime<Utc>,
}

/// A status to send now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Send {
    pub device_id: String,
    pub handle: Handle,
    pub status: Status,
    pub attempt: u64,
}

#[derive(Debug, Default)]
pub struct Deliveries {
    waiting: HashMap<String, Waiting>,
    /// One connection at a time.
    in_flight: Option<InFlight>,
    attempts: u64,
}

impl Deliveries {
    /// Forgets every phone and any connection in progress. Attempt numbers
    /// carry on, so a late result can never match a newer attempt.
    pub fn clear(&mut self) {
        self.waiting.clear();
        self.in_flight = None;
    }

    /// A valid frame from a phone that has not been told `wanted`.
    /// `matched_at` is used only for a phone not already waiting.
    pub fn heard(
        &mut self,
        device_id: &str,
        wanted: Status,
        handle: &Handle,
        now: DateTime<Utc>,
        matched_at: Option<DateTime<Utc>>,
    ) {
        match self.waiting.get_mut(device_id) {
            Some(phone) if phone.wanted == wanted => {
                phone.handle = handle.clone();
                phone.heard_at = now;
            }
            _ => {
                let phone = Waiting {
                    wanted,
                    handle: handle.clone(),
                    heard_at: now,
                    since: now,
                    matched_at,
                    failures: 0,
                    retry_at: None,
                };
                self.waiting.insert(device_id.to_string(), phone);
            }
        }
    }

    /// Already waiting to be told this.
    pub fn is_waiting(&self, device_id: &str, wanted: Status) -> bool {
        self.waiting
            .get(device_id)
            .is_some_and(|w| w.wanted == wanted)
    }

    /// Nothing is left to tell this phone.
    pub fn forget(&mut self, device_id: &str) {
        self.waiting.remove(device_id);
    }

    /// The next status to send, if the connection is free: a new registration
    /// first, then `replaced`, then everything else.
    pub fn next(&mut self, now: DateTime<Utc>) -> Option<Send> {
        if let Some(stuck) = self.in_flight.clone() {
            if now - stuck.since <= GIVE_UP {
                return None;
            }
            self.finished(&stuck.device_id, stuck.attempt, false, now);
        }
        let due =
            |w: &Waiting| now - w.heard_at <= HEARD_LATELY && w.retry_at.is_none_or(|at| now >= at);
        let rank = |w: &Waiting| {
            let new = w.matched_at.is_some_and(|at| now - at < AFTER_MATCHES);
            match w.wanted {
                Status::Active if new => 0,
                Status::Replaced => 1,
                Status::Active => 2,
            }
        };
        let (device_id, phone) = self
            .waiting
            .iter()
            .filter(|(_, w)| due(w))
            .min_by_key(|(id, w)| (rank(w), w.failures, w.since, id.as_str()))?;
        self.attempts += 1;
        let send = Send {
            device_id: device_id.clone(),
            handle: phone.handle.clone(),
            status: phone.wanted,
            attempt: self.attempts,
        };
        self.in_flight = Some(InFlight {
            attempt: self.attempts,
            device_id: send.device_id.clone(),
            since: now,
        });
        Some(send)
    }

    /// The result of an attempt. A late one, from an attempt already given
    /// up, never frees the connection that replaced it.
    pub fn finished(&mut self, device_id: &str, attempt: u64, ok: bool, now: DateTime<Utc>) {
        let current = self
            .in_flight
            .as_ref()
            .is_some_and(|f| f.attempt == attempt);
        if current {
            self.in_flight = None;
        }
        if ok {
            // Kept if something else is wanted by now; the next frame says.
            self.forget(device_id);
        } else if current && let Some(phone) = self.waiting.get_mut(device_id) {
            let wait = match QUICK_RETRY_SECONDS.get(phone.failures) {
                Some(&seconds) => TimeDelta::seconds(seconds),
                None if phone.matched_at.is_some_and(|at| now - at < AFTER_MATCHES) => {
                    AFTER_MATCHES_RETRY
                }
                None => SLOW_RETRY,
            };
            phone.failures += 1;
            phone.retry_at = Some(now + wait);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + seconds, 0).unwrap()
    }

    fn hear(d: &mut Deliveries, id: &str, wanted: Status, now: i64, matched: Option<i64>) {
        d.heard(id, wanted, &Handle(id.into()), at(now), matched.map(at));
    }

    /// Fails each send as soon as it is due, hearing the phone every second.
    fn attempt_times(matched: Option<i64>, until: i64) -> Vec<i64> {
        let mut d = Deliveries::default();
        let mut times = Vec::new();
        for now in 0..until {
            hear(&mut d, "a", Status::Active, now, matched);
            if let Some(send) = d.next(at(now)) {
                times.push(now);
                d.finished("a", send.attempt, false, at(now));
            }
        }
        times
    }

    #[test]
    fn retries_after_5_10_30_seconds_then_every_10_minutes() {
        assert_eq!(attempt_times(None, 1900), [0, 5, 15, 45, 645, 1245, 1845]);
    }

    #[test]
    fn for_10_minutes_after_matches_retries_every_30_seconds() {
        let times = attempt_times(Some(0), 1300);
        assert_eq!(times[..6], [0, 5, 15, 45, 75, 105]);
        let late: Vec<i64> = times.into_iter().filter(|&t| t >= 570).collect();
        assert_eq!(late, [585, 615, 1215]);
    }

    #[test]
    fn a_new_registration_goes_first_then_replaced_then_the_rest() {
        let mut d = Deliveries::default();
        hear(&mut d, "old", Status::Active, 0, None);
        hear(&mut d, "blocked", Status::Replaced, 1, None);
        hear(&mut d, "new", Status::Active, 2, Some(2));
        for expected in ["new", "blocked", "old"] {
            let send = d.next(at(3)).unwrap();
            assert_eq!(send.device_id, expected);
            assert_eq!(d.next(at(3)), None, "one at a time");
            d.finished(expected, send.attempt, true, at(3));
        }
        assert_eq!(d.next(at(3)), None);
    }

    #[test]
    fn a_phone_not_heard_lately_is_not_tried() {
        let mut d = Deliveries::default();
        hear(&mut d, "a", Status::Active, 0, None);
        assert_eq!(d.next(at(16)), None);
        hear(&mut d, "a", Status::Active, 20, None);
        assert!(d.next(at(20)).is_some());
    }

    #[test]
    fn a_lost_result_does_not_block_and_a_late_one_frees_nothing() {
        let mut d = Deliveries::default();
        hear(&mut d, "a", Status::Active, 0, None);
        let old = d.next(at(0)).unwrap();
        hear(&mut d, "b", Status::Active, 26, None);
        let newer = d.next(at(26)).unwrap();
        assert_eq!(newer.device_id, "b");
        d.finished("a", old.attempt, false, at(27));
        hear(&mut d, "c", Status::Active, 27, None);
        assert_eq!(d.next(at(27)), None, "still busy");
    }
}
