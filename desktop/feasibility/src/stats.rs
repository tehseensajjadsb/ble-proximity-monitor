//! Gap and signal statistics. No Bluetooth or I/O: the caller supplies the time.

use chrono::{DateTime, TimeDelta, Utc};

/// The milestone 0 limit: a gap of this length or more fails the check.
pub const GAP_LIMIT: TimeDelta = TimeDelta::seconds(60);

/// Sighting times for one phone (one device ID and instance ID).
#[derive(Debug, Clone, Copy)]
pub struct Track {
    first_seen: DateTime<Utc>,
    last_seen: DateTime<Utc>,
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
    pub fn new(now: DateTime<Utc>) -> Self {
        Self {
            first_seen: now,
            last_seen: now,
            count: 1,
            longest_gap: TimeDelta::zero(),
            gaps_over_limit: 0,
        }
    }

    /// Records a sighting. Returns the gap it closed if that gap reached the limit.
    pub fn sighting(&mut self, now: DateTime<Utc>) -> Option<TimeDelta> {
        let gap = now - self.last_seen;
        self.last_seen = now;
        self.count += 1;
        self.longest_gap = self.longest_gap.max(gap);
        if gap >= GAP_LIMIT {
            self.gaps_over_limit += 1;
            return Some(gap);
        }
        None
    }

    pub fn summary(&self, now: DateTime<Utc>) -> Summary {
        let since_last = now - self.last_seen;
        Summary {
            count: self.count,
            observed: now - self.first_seen,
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

    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + seconds, 0).unwrap()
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
