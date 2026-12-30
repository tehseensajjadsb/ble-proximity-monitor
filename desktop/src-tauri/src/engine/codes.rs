//! Checking the code of an identity frame (spec section 4.3). Pure logic.

use chrono::{DateTime, TimeDelta, Utc};

use crate::protocol::v2::{self, DeviceId};

/// How often one device's wrong codes are searched for in other slots.
const CLOCK_CHECK_EVERY: TimeDelta = TimeDelta::minutes(1);
/// A valid code this recent means a wrong one is not the phone's clock.
const VALID_RECENTLY: TimeDelta = TimeDelta::minutes(1);
/// 24 hours either way.
const CLOCK_SEARCH: u32 = 96;
/// "Phone clock is wrong" is dropped if no such frame is heard for this long.
const CLOCK_SHOWN: TimeDelta = TimeDelta::minutes(2);
/// Wrong codes this far apart are not one run.
const RUN_GAP: TimeDelta = TimeDelta::seconds(30);
const RUN_REPORTED: TimeDelta = TimeDelta::minutes(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Valid {
        slot: u32,
    },
    ClockWrong,
    /// `report` once such codes have continued for a minute.
    Invalid {
        report: bool,
    },
}

/// The valid code of each slot around one time.
type Valid = [(u32, [u8; 5]); 3];

/// What is remembered about one device's codes.
#[derive(Debug, Default)]
pub struct Codes {
    /// The valid codes of the slots around one time, to save the HMACs.
    cache: Option<(u32, Valid)>,
    valid_at: Option<DateTime<Utc>>,
    checked_at: Option<DateTime<Utc>>,
    /// How many slots a wrong clock was found to be out by.
    clock_offset: Option<i64>,
    clock_wrong_at: Option<DateTime<Utc>>,
    /// The first and latest of the current run of wrong codes.
    run: Option<(DateTime<Utc>, DateTime<Utc>)>,
}

impl Codes {
    /// `last_slot` and `last_seen` are what the database holds, for the first
    /// frame after a restart.
    pub fn check(
        &mut self,
        k_adv: &[u8; 32],
        id: DeviceId,
        code: [u8; 5],
        at: DateTime<Utc>,
        last_slot: Option<u32>,
        last_seen: Option<DateTime<Utc>>,
    ) -> Verdict {
        let now = v2::slot(at.timestamp());
        let cached = match self.cache {
            Some((slot, codes)) if slot == now => codes,
            _ => {
                let codes = [now.saturating_sub(1), now, now.saturating_add(1)]
                    .map(|slot| (slot, v2::identity_code(k_adv, id, slot)));
                self.cache = Some((now, codes));
                codes
            }
        };
        let found = cached.iter().find(|(_, c)| v2::matches(c, &code));
        // An older slot than one already accepted is a copy, or a clock set back.
        if let Some(&(slot, _)) = found
            && last_slot.is_none_or(|last| slot >= last)
        {
            self.valid_at = Some(at);
            self.clock_wrong_at = None;
            self.clock_offset = None;
            self.checked_at = None;
            return Verdict::Valid { slot };
        }

        // Only a slot newer than any accepted can be a wrong clock: anything
        // older may be a copy.
        let is_from = |slot: u32| {
            last_slot.is_none_or(|last| slot > last)
                && v2::matches(&v2::identity_code(k_adv, id, slot), &code)
        };
        let out_by = |slot: u32| i64::from(slot) - i64::from(now);
        // A clock already found wrong is looked for where it was, so that other
        // codes cannot hide it.
        let mut wrong = self.clock_offset.and_then(|offset| {
            (offset - 1..=offset + 1)
                .filter_map(|o| u32::try_from(i64::from(now) + o).ok())
                .find(|&slot| is_from(slot))
        });
        if wrong.is_none()
            && self
                .checked_at
                .is_none_or(|t| (at - t).abs() >= CLOCK_CHECK_EVERY)
        {
            self.checked_at = Some(at);
            let valid_recently = self
                .valid_at
                .or(last_seen)
                .is_some_and(|t| (at - t).abs() < VALID_RECENTLY);
            if !valid_recently {
                wrong = (now.saturating_sub(CLOCK_SEARCH)..=now.saturating_add(CLOCK_SEARCH))
                    .find(|&slot| is_from(slot));
            }
        }
        if let Some(slot) = wrong {
            self.clock_offset = Some(out_by(slot));
            self.clock_wrong_at = Some(at);
            return Verdict::ClockWrong;
        }
        let since = match self.run {
            Some((since, latest)) if (at - latest).abs() <= RUN_GAP => since,
            _ => at,
        };
        self.run = Some((since, at));
        Verdict::Invalid {
            report: at - since >= RUN_REPORTED,
        }
    }

    pub fn clock_is_wrong(&self, now: DateTime<Utc>) -> bool {
        self.clock_wrong_at
            .is_some_and(|at| (now - at).abs() < CLOCK_SHOWN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 32] = [7; 32];
    const ID: DeviceId = [1, 2, 3, 4, 5, 6];

    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + seconds, 0).unwrap()
    }

    /// The code a phone sends `seconds` in, with its clock `slots` out.
    fn code(seconds: i64, slots: i64) -> [u8; 5] {
        let slot = i64::from(v2::slot(at(seconds).timestamp())) + slots;
        v2::identity_code(&KEY, ID, slot.try_into().unwrap())
    }

    fn check(codes: &mut Codes, seconds: i64, sent: [u8; 5], last: Option<u32>) -> Verdict {
        codes.check(&KEY, ID, sent, at(seconds), last, None)
    }

    #[test]
    fn other_wrong_codes_are_not_taken_for_the_wrong_clock() {
        let mut codes = Codes::default();
        assert_eq!(check(&mut codes, 0, code(0, 8), None), Verdict::ClockWrong);
        for seconds in 1..200 {
            let forged = check(&mut codes, seconds, [9; 5], None);
            assert!(matches!(forged, Verdict::Invalid { .. }), "{seconds}");
            let real = check(&mut codes, seconds, code(seconds, 8), None);
            assert_eq!(real, Verdict::ClockWrong, "{seconds}");
        }
    }

    #[test]
    fn a_slot_not_newer_than_the_last_accepted_is_not_a_wrong_clock() {
        let now = v2::slot(at(0).timestamp());
        for behind in [0, 4] {
            let mut codes = Codes::default();
            let last = Some(now - behind);
            let old = v2::identity_code(&KEY, ID, now - 4);
            let verdict = check(&mut codes, 0, old, last);
            assert!(matches!(verdict, Verdict::Invalid { .. }), "{behind}");
        }
    }
}
