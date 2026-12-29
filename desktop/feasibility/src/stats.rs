//! Gap and signal statistics. No Bluetooth or I/O: the caller supplies the time.

use chrono::{DateTime, TimeDelta, Utc};

/// The milestone 0 limit: a gap of this length or more fails the check.
pub const GAP_LIMIT: TimeDelta = TimeDelta::seconds(60);

/// A moment read from both clocks.
#[derive(Debug, Clone, Copy)]
pub struct Stamp {
    /// Wall clock. It counts time asleep, but can be set backwards.
    pub wall: DateTime<Utc>,
    /// Monotonic time since the program started. It stops during sleep.
    pub uptime: TimeDelta,
}

impl Stamp {
    /// The longer of the two, so that neither clock can hide a gap.
    pub fn since(self, earlier: Stamp) -> TimeDelta {
        (self.wall - earlier.wall).max(self.uptime - earlier.uptime)
    }
}

/// How long the milestone 0 run has to last. The specs say 3 hours; the project
/// owner reduced it to 1 hour on 2026-12-30.
pub const REQUIRED_RUN: TimeDelta = TimeDelta::minutes(60);

/// What one run says about the gap requirement, and nothing else.
#[derive(Debug, PartialEq, Eq)]
pub enum GapCheck {
    Met,
    NotMet,
    TooShort,
    /// The computer slept, or two transmitters sent the same identity.
    Invalid,
}

pub fn gap_check(summary: &Summary, sleeps: u32, returns: u32) -> GapCheck {
    if sleeps > 0 || returns > 0 {
        GapCheck::Invalid
    } else if summary.gaps_over_limit > 0 {
        GapCheck::NotMet
    } else if summary.observed < REQUIRED_RUN {
        GapCheck::TooShort
    } else {
        GapCheck::Met
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum SourceChange {
    Same,
    New,
    /// A source that had been replaced is back, so two are transmitting.
    Returned,
}

/// How long an earlier source may still be heard after a new one appears. A
/// phone that restarts advertising can overlap the old and new advertisements.
const HANDOVER: TimeDelta = TimeDelta::seconds(5);

/// Which Bluetooth peripherals have sent one phone's identity. A phone that
/// changes its address stops using the old one after a short overlap.
#[derive(Debug)]
pub struct Sources<T> {
    current: T,
    replaced: Vec<T>,
    /// When a source not seen before last appeared.
    newest_at: Option<Stamp>,
    pub returns: u32,
}

impl<T: PartialEq> Sources<T> {
    pub fn new(first: T) -> Self {
        Self {
            current: first,
            replaced: Vec::new(),
            newest_at: None,
            returns: 0,
        }
    }

    pub fn heard(&mut self, source: T, now: Stamp) -> SourceChange {
        if source == self.current {
            return SourceChange::Same;
        }
        let known = self.replaced.iter().position(|old| *old == source);
        if let Some(index) = known {
            self.replaced.swap_remove(index);
        }
        self.replaced
            .push(std::mem::replace(&mut self.current, source));
        if known.is_none() {
            self.newest_at = Some(now);
            SourceChange::New
        } else if self.newest_at.is_some_and(|at| now.since(at) <= HANDOVER) {
            SourceChange::Same
        } else {
            self.returns += 1;
            SourceChange::Returned
        }
    }
}

/// Sighting times for one phone (one device ID and instance ID).
#[derive(Debug, Clone, Copy)]
pub struct Track {
    first_seen: Stamp,
    last_seen: Stamp,
    count: u64,
    longest_gap: TimeDelta,
    gaps_over_limit: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Summary {
    pub count: u64,
    /// From the first sighting until now.
    pub observed: TimeDelta,
    pub since_last: TimeDelta,
    /// Includes the still-open gap since the last sighting.
    pub longest_gap: TimeDelta,
    /// Includes the still-open gap if it has already reached the limit.
    pub gaps_over_limit: u32,
}

impl Track {
    pub fn new(now: Stamp) -> Self {
        Self {
            first_seen: now,
            last_seen: now,
            count: 1,
            longest_gap: TimeDelta::zero(),
            gaps_over_limit: 0,
        }
    }

    /// Records a sighting. Returns the gap it closed if that gap reached the limit.
    pub fn sighting(&mut self, now: Stamp) -> Option<TimeDelta> {
        let gap = now.since(self.last_seen);
        self.last_seen = now;
        self.count += 1;
        self.longest_gap = self.longest_gap.max(gap);
        if gap >= GAP_LIMIT {
            self.gaps_over_limit += 1;
            return Some(gap);
        }
        None
    }

    pub fn summary(&self, now: Stamp) -> Summary {
        let since_last = now.since(self.last_seen);
        Summary {
            count: self.count,
            observed: now.since(self.first_seen),
            since_last,
            longest_gap: self.longest_gap.max(since_last),
            gaps_over_limit: self.gaps_over_limit + u32::from(since_last >= GAP_LIMIT),
        }
    }
}

/// RSSI readings in dBm, summarised.
#[derive(Debug, PartialEq)]
pub struct RssiSummary {
    pub count: usize,
    pub min: i16,
    pub median: f64,
    pub mean: f64,
    pub max: i16,
}

pub fn summarise_rssi(readings: &[i16]) -> Option<RssiSummary> {
    let mut sorted = readings.to_vec();
    sorted.sort_unstable();
    let (&min, &max) = (sorted.first()?, sorted.last()?);
    let count = sorted.len();
    let middle = f64::from(sorted[(count - 1) / 2]) + f64::from(sorted[count / 2]);
    let total: f64 = sorted.iter().map(|&r| f64::from(r)).sum();
    Some(RssiSummary {
        count,
        min,
        median: middle / 2.0,
        mean: total / count as f64,
        max,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clocks(wall: i64, uptime: i64) -> Stamp {
        Stamp {
            wall: DateTime::from_timestamp(1_800_000_000 + wall, 0).unwrap(),
            uptime: TimeDelta::seconds(uptime),
        }
    }

    fn at(seconds: i64) -> Stamp {
        clocks(seconds, seconds)
    }

    #[test]
    fn a_clock_set_backwards_does_not_hide_a_gap() {
        let mut track = Track::new(clocks(1000, 0));
        assert_eq!(
            track.sighting(clocks(100, 90)),
            Some(TimeDelta::seconds(90))
        );
    }

    #[test]
    fn time_asleep_still_counts_as_a_gap() {
        let mut track = Track::new(at(0));
        assert_eq!(
            track.sighting(clocks(600, 2)),
            Some(TimeDelta::seconds(600))
        );
    }

    #[test]
    fn gap_check_needs_a_long_clean_run() {
        let mut track = Track::new(at(0));
        for t in 1..=120 {
            track.sighting(at(t * 30));
        }
        let full = track.summary(at(3_600));
        assert_eq!(gap_check(&full, 0, 0), GapCheck::Met);
        assert_eq!(gap_check(&full, 1, 0), GapCheck::Invalid);
        assert_eq!(gap_check(&full, 0, 1), GapCheck::Invalid);
        assert_eq!(gap_check(&track.summary(at(3_660)), 0, 0), GapCheck::NotMet);
        let short = Track::new(at(0)).summary(at(30));
        assert_eq!(gap_check(&short, 0, 0), GapCheck::TooShort);
    }

    #[test]
    fn a_source_coming_back_means_two_transmitters() {
        let mut sources = Sources::new('a');
        assert_eq!(sources.heard('a', at(0)), SourceChange::Same);
        assert_eq!(sources.heard('b', at(10)), SourceChange::New);
        assert_eq!(sources.heard('c', at(20)), SourceChange::New);
        assert_eq!(sources.returns, 0);
        assert_eq!(sources.heard('a', at(30)), SourceChange::Returned);
        assert_eq!(sources.heard('c', at(31)), SourceChange::Returned);
        assert_eq!(sources.returns, 2);
    }

    #[test]
    fn an_overlap_during_a_handover_is_not_a_second_transmitter() {
        let mut sources = Sources::new('a');
        assert_eq!(sources.heard('b', at(100)), SourceChange::New);
        assert_eq!(sources.heard('a', at(101)), SourceChange::Same);
        assert_eq!(sources.heard('b', at(102)), SourceChange::Same);
        // A later handover, overlapping with the source that flickered before.
        assert_eq!(sources.heard('c', at(900)), SourceChange::New);
        assert_eq!(sources.heard('b', at(901)), SourceChange::Same);
        assert_eq!(sources.heard('c', at(902)), SourceChange::Same);
        assert_eq!(sources.returns, 0);
    }

    #[test]
    fn alternation_that_outlasts_a_handover_is_counted() {
        let mut sources = Sources::new('a');
        sources.heard('b', at(0));
        for t in 1..=20 {
            sources.heard(if t % 2 == 0 { 'b' } else { 'a' }, at(t));
        }
        assert_eq!(sources.returns, 15);
    }
    #[test]
    fn longest_gap_is_between_sightings() {
        let mut track = Track::new(at(0));
        assert_eq!(track.sighting(at(5)), None);
        assert_eq!(track.sighting(at(35)), None);
        assert_eq!(track.sighting(at(36)), None);
        let summary = track.summary(at(37));
        assert_eq!(summary.longest_gap, TimeDelta::seconds(30));
        assert_eq!(summary.gaps_over_limit, 0);
        assert_eq!(summary.count, 4);
        assert_eq!(summary.observed, TimeDelta::seconds(37));
    }

    #[test]
    fn sixty_seconds_counts_as_over_the_limit() {
        let mut track = Track::new(at(0));
        assert_eq!(track.sighting(at(59)), None);
        assert_eq!(track.sighting(at(119)), Some(TimeDelta::seconds(60)));
        assert_eq!(track.summary(at(119)).gaps_over_limit, 1);
    }

    #[test]
    fn a_phone_that_stops_is_counted_without_a_later_sighting() {
        let mut track = Track::new(at(0));
        track.sighting(at(10));
        let summary = track.summary(at(3600));
        assert_eq!(summary.longest_gap, TimeDelta::seconds(3590));
        assert_eq!(summary.since_last, TimeDelta::seconds(3590));
        assert_eq!(summary.gaps_over_limit, 1);
    }

    #[test]
    fn rssi_summary() {
        assert_eq!(summarise_rssi(&[]), None);
        assert_eq!(
            summarise_rssi(&[-60, -80, -70, -62]),
            Some(RssiSummary {
                count: 4,
                min: -80,
                median: -66.0,
                mean: -68.0,
                max: -60
            })
        );
        assert_eq!(summarise_rssi(&[-50]).unwrap().median, -50.0);
    }
}
