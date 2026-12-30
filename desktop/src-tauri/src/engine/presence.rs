//! Deciding who is present from signal readings (spec section 9). Pure logic.

use std::collections::VecDeque;

use chrono::{DateTime, TimeDelta, Utc};

use super::settings::Settings;

/// Smoothed RSSI is the mean of the readings this recent.
const WINDOW: TimeDelta = TimeDelta::seconds(30);
const READINGS_TO_ENTER: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    /// `at` is the start of the candidate period.
    Enter { at: DateTime<Utc>, rssi: i16 },
    /// `at` is the last in-range sighting.
    Leave { at: DateTime<Utc>, rssi: i16 },
}

#[derive(Debug, Clone, Copy)]
enum State {
    Away {
        /// Start of the candidate period, and readings heard in it.
        candidate: Option<(DateTime<Utc>, u32)>,
    },
    Present {
        in_range_at: DateTime<Utc>,
        in_range_rssi: i16,
    },
}

/// Cloned by the engine, so that a change is only kept once it is saved.
#[derive(Debug, Clone)]
pub struct Presence {
    readings: VecDeque<(DateTime<Utc>, i16)>,
    state: State,
}

impl Default for Presence {
    fn default() -> Self {
        Self {
            readings: VecDeque::new(),
            state: State::Away { candidate: None },
        }
    }
}

impl Presence {
    pub fn is_present(&self) -> bool {
        matches!(self.state, State::Present { .. })
    }

    /// Mean of the readings from the last 30 seconds, if there are any.
    pub fn smoothed(&self, now: DateTime<Utc>) -> Option<f64> {
        let recent = self.readings.iter().filter(|(at, _)| now - *at <= WINDOW);
        let (sum, count) = recent.fold((0.0, 0u32), |(s, n), (_, r)| (s + f64::from(*r), n + 1));
        (count > 0).then(|| sum / f64::from(count))
    }

    pub fn sighting(&mut self, now: DateTime<Utc>, rssi: i16, settings: &Settings) -> Vec<Change> {
        // Settle anything that fell due before this reading arrived.
        let mut changes: Vec<Change> = self.evaluate(now, settings).into_iter().collect();

        self.observe(now, rssi);
        let Some(mean) = self.smoothed(now) else {
            return changes;
        };
        match &mut self.state {
            State::Away { candidate } => {
                if mean < settings.enter_rssi as f64 {
                    *candidate = None;
                } else {
                    candidate.get_or_insert((now, 0)).1 += 1;
                }
            }
            State::Present {
                in_range_at,
                in_range_rssi,
            } => {
                if mean >= settings.leave_rssi as f64 {
                    *in_range_at = now;
                    *in_range_rssi = mean.round() as i16;
                }
            }
        }
        changes.extend(self.evaluate(now, settings));
        changes
    }

    /// Records a reading without judging presence, for phones that must not
    /// be logged but still show a signal.
    pub fn observe(&mut self, now: DateTime<Utc>, rssi: i16) {
        self.readings.push_back((now, rssi));
        while self
            .readings
            .front()
            .is_some_and(|(at, _)| now - *at > WINDOW)
        {
            self.readings.pop_front();
        }
    }

    /// Ends presence and any candidate period, without a change to report.
    pub fn stop(&mut self) {
        self.state = State::Away { candidate: None };
    }

    /// Also call once a second, so that silence is noticed.
    pub fn evaluate(&mut self, now: DateTime<Utc>, settings: &Settings) -> Option<Change> {
        let mean = self.smoothed(now);
        match &mut self.state {
            State::Away { candidate } => {
                let (start, count) = (*candidate)?;
                let Some(mean) = mean.filter(|m| *m >= settings.enter_rssi as f64) else {
                    *candidate = None;
                    return None;
                };
                let held = now - start >= TimeDelta::seconds(settings.enter_seconds);
                if !held || count < READINGS_TO_ENTER {
                    return None;
                }
                let rssi = mean.round() as i16;
                // The last reading, not this moment, was last in range.
                let in_range_at = self.readings.back().map_or(now, |(at, _)| *at);
                self.state = State::Present {
                    in_range_at,
                    in_range_rssi: rssi,
                };
                Some(Change::Enter { at: start, rssi })
            }
            State::Present {
                in_range_at,
                in_range_rssi,
            } => {
                if now - *in_range_at < TimeDelta::seconds(settings.leave_seconds) {
                    return None;
                }
                let change = Change::Leave {
                    at: *in_range_at,
                    rssi: *in_range_rssi,
                };
                self.state = State::Away { candidate: None };
                Some(change)
            }
        }
    }

    /// Forgets presence and any candidate period, keeping nothing.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: f64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap()
            + TimeDelta::milliseconds((seconds * 1000.0) as i64)
    }

    fn feed(p: &mut Presence, from: u32, to: u32, rssi: i16) -> Vec<Change> {
        (from..=to)
            .flat_map(|t| p.sighting(at(t.into()), rssi, &Settings::default()))
            .collect()
    }

    #[test]
    fn enters_after_enter_seconds_dated_at_the_start() {
        let mut p = Presence::default();
        assert_eq!(feed(&mut p, 0, 4, -60), []);
        assert_eq!(
            feed(&mut p, 5, 5, -60),
            [Change::Enter {
                at: at(0.0),
                rssi: -60
            }]
        );
    }

    #[test]
    fn two_readings_are_not_enough() {
        let mut p = Presence::default();
        let s = Settings::default();
        assert_eq!(p.sighting(at(0.0), -60, &s), []);
        assert_eq!(p.sighting(at(4.0), -60, &s), []);
        assert_eq!(p.evaluate(at(5.0), &s), None);
        assert!(!p.is_present());
    }

    #[test]
    fn a_silence_longer_than_the_window_cancels_the_candidate() {
        let mut p = Presence::default();
        let s = Settings::default();
        feed(&mut p, 0, 2, -60);
        assert_eq!(p.evaluate(at(33.0), &s), None);
        // A new candidate starts here, not at zero.
        assert_eq!(feed(&mut p, 40, 44, -60), []);
        assert_eq!(
            feed(&mut p, 45, 45, -60),
            [Change::Enter {
                at: at(40.0),
                rssi: -60
            }]
        );
    }

    #[test]
    fn weak_signal_never_enters() {
        let mut p = Presence::default();
        assert_eq!(feed(&mut p, 0, 60, -71), []);
    }

    #[test]
    fn leave_is_dated_at_the_last_in_range_sighting() {
        let mut p = Presence::default();
        let s = Settings::default();
        feed(&mut p, 0, 20, -60);
        // Out of range from here; the mean drops below -80 after a few readings.
        assert_eq!(feed(&mut p, 21, 40, -95), []);
        assert_eq!(p.evaluate(at(216.0), &s), None);
        let change = p.evaluate(at(217.0), &s);
        // At t=37 the window holds 14 readings of -60 and 17 of -95, a mean of
        // -79.2; a second later it is below -80.
        assert_eq!(
            change,
            Some(Change::Leave {
                at: at(37.0),
                rssi: -79
            })
        );
    }
}
