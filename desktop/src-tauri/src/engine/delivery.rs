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

#[derive(Debug, Default)]
pub struct Deliveries {
    phones: HashMap<Target, Delivery>,
    /// One connection at a time.
    in_flight: Option<(Target, Status, DateTime<Utc>)>,
}

impl Deliveries {
    /// Call when a phone is heard. True if the status should be sent now.
    pub fn heard(&mut self, target: &Target, wanted: Status, now: DateTime<Utc>) -> bool {
        if let Some((stuck, status, since)) = self.in_flight.clone()
            && now - since > GIVE_UP
        {
            self.finished(&stuck, status, false, now);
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
            return false;
        }
        self.in_flight = Some((target.clone(), wanted, now));
        true
    }

    pub fn finished(&mut self, target: &Target, status: Status, ok: bool, now: DateTime<Utc>) {
        if self
            .in_flight
            .as_ref()
            .is_some_and(|(t, s, _)| t == target && *s == status)
        {
            self.in_flight = None;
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
        assert!(d.heard(&a, Status::Active, at(0)));
        assert!(!d.heard(&a, Status::Active, at(1)), "already in flight");
        d.finished(&a, Status::Active, true, at(2));
        assert!(!d.heard(&a, Status::Active, at(3)));
        assert!(d.heard(&a, Status::Conflict, at(4)));
    }

    #[test]
    fn retries_after_5_10_30_and_then_every_60_seconds() {
        let mut d = Deliveries::default();
        let a = target("a");
        let mut now = 0;
        assert!(d.heard(&a, Status::Active, at(now)));
        for wait in [5, 10, 30, 60, 60] {
            d.finished(&a, Status::Active, false, at(now));
            assert!(!d.heard(&a, Status::Active, at(now + wait - 1)));
            now += wait;
            assert!(d.heard(&a, Status::Active, at(now)), "after {wait} s");
        }
    }

    #[test]
    fn one_at_a_time_and_a_lost_result_does_not_block_for_ever() {
        let mut d = Deliveries::default();
        let (a, b) = (target("a"), target("b"));
        assert!(d.heard(&a, Status::Active, at(0)));
        assert!(!d.heard(&b, Status::Active, at(1)));
        assert!(d.heard(&b, Status::Active, at(16)));
    }
}
