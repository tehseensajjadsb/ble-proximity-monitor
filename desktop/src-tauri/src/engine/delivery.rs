//! Which phone still needs to be told its status (spec section 10). Kept in
//! memory only; sending once more after a restart is harmless.

use std::collections::HashMap;

use chrono::{DateTime, TimeDelta, Utc};

use crate::protocol::Status;

const RETRY_SECONDS: [i64; 4] = [5, 10, 30, 60];
/// A send with no result after this long is taken as failed.
const GIVE_UP: TimeDelta = TimeDelta::seconds(15);

/// (device ID, instance ID), in hex.
pub type Target = (String, String);

#[derive(Debug)]
struct Delivery {
    wanted: Status,
    delivered: Option<Status>,
    failures: usize,
    retry_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
struct InFlight {
    attempt: u64,
    target: Target,
    status: Status,
    since: DateTime<Utc>,
}

#[derive(Debug, Default)]
pub struct Deliveries {
    phones: HashMap<Target, Delivery>,
    /// One connection at a time.
    in_flight: Option<InFlight>,
    attempts: u64,
}

impl Deliveries {
    /// Forgets every phone and any connection in progress. Attempt numbers
    /// carry on, so a late result can never match a newer attempt.
    pub fn clear(&mut self) {
        self.phones.clear();
        self.in_flight = None;
    }

    /// Call when a phone is heard. Returns an attempt number if the status
    /// should be sent now.
    pub fn heard(&mut self, target: &Target, wanted: Status, now: DateTime<Utc>) -> Option<u64> {
        if let Some(stuck) = self.in_flight.clone()
            && now - stuck.since > GIVE_UP
        {
            self.finished(&stuck.target, stuck.status, stuck.attempt, false, now);
        }
        let phone = self.phones.entry(target.clone()).or_insert(Delivery {
            wanted,
            delivered: None,
            failures: 0,
            retry_at: None,
        });
        if phone.wanted != wanted {
            phone.wanted = wanted;
            phone.failures = 0;
            phone.retry_at = None;
        }
        let due = phone.retry_at.is_none_or(|at| now >= at);
        if self.in_flight.is_some() || phone.delivered == Some(wanted) || !due {
            return None;
        }
        self.attempts += 1;
        self.in_flight = Some(InFlight {
            attempt: self.attempts,
            target: target.clone(),
            status: wanted,
            since: now,
        });
        Some(self.attempts)
    }

    /// The result of an attempt. A late one, from an attempt already given
    /// up, never frees the connection that replaced it.
    pub fn finished(
        &mut self,
        target: &Target,
        status: Status,
        attempt: u64,
        ok: bool,
        now: DateTime<Utc>,
    ) {
        let current = self
            .in_flight
            .as_ref()
            .is_some_and(|f| f.attempt == attempt);
        if current {
            self.in_flight = None;
        } else if !ok {
            return;
        }
        let Some(phone) = self.phones.get_mut(target) else {
            return;
        };
        if ok {
            phone.delivered = Some(status);
            phone.failures = 0;
            phone.retry_at = None;
        } else if phone.wanted == status {
            let wait = RETRY_SECONDS[phone.failures.min(RETRY_SECONDS.len() - 1)];
            phone.failures += 1;
            phone.retry_at = Some(now + TimeDelta::seconds(wait));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + seconds, 0).unwrap()
    }

    fn target(name: &str) -> Target {
        (name.into(), "00000001".into())
    }

    #[test]
    fn sends_until_delivered_then_only_on_a_change() {
        let mut d = Deliveries::default();
        let a = target("a");
        let first = d.heard(&a, Status::Active, at(0)).unwrap();
        assert_eq!(d.heard(&a, Status::Active, at(1)), None, "in flight");
        d.finished(&a, Status::Active, first, true, at(2));
        assert_eq!(d.heard(&a, Status::Active, at(3)), None);
        assert!(d.heard(&a, Status::Conflict, at(4)).is_some());
    }

    #[test]
    fn retries_after_5_10_30_and_then_every_60_seconds() {
        let mut d = Deliveries::default();
        let a = target("a");
        let mut now = 0;
        let mut attempt = d.heard(&a, Status::Active, at(now)).unwrap();
        for wait in [5, 10, 30, 60, 60] {
            d.finished(&a, Status::Active, attempt, false, at(now));
            assert_eq!(d.heard(&a, Status::Active, at(now + wait - 1)), None);
            now += wait;
            attempt = d
                .heard(&a, Status::Active, at(now))
                .unwrap_or_else(|| panic!("after {wait} s"));
        }
    }

    #[test]
    fn one_at_a_time_and_a_lost_result_does_not_block_for_ever() {
        let mut d = Deliveries::default();
        let (a, b) = (target("a"), target("b"));
        assert!(d.heard(&a, Status::Active, at(0)).is_some());
        assert_eq!(d.heard(&b, Status::Active, at(1)), None);
        assert!(d.heard(&b, Status::Active, at(16)).is_some());
    }

    #[test]
    fn attempt_numbers_carry_on_after_clearing() {
        let mut d = Deliveries::default();
        let a = target("a");
        let old = d.heard(&a, Status::Active, at(0)).unwrap();
        d.clear();
        let newer = d.heard(&a, Status::Active, at(1)).unwrap();
        assert_ne!(old, newer);
    }

    #[test]
    fn a_late_result_does_not_free_the_newer_attempt() {
        let mut d = Deliveries::default();
        let (a, b) = (target("a"), target("b"));
        let old = d.heard(&a, Status::Active, at(0)).unwrap();
        let newer = d.heard(&a, Status::Active, at(21)).or_else(|| {
            // The give-up at 21 s starts the 5 s retry wait.
            d.heard(&a, Status::Active, at(26))
        });
        assert!(newer.is_some_and(|n| n != old));
        d.finished(&a, Status::Active, old, false, at(27));
        assert_eq!(d.heard(&b, Status::Active, at(28)), None, "still busy");
    }
}
