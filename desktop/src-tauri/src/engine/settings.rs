//! The four presence settings (spec section 9).

use std::ops::RangeInclusive;

use chrono::{DateTime, Utc};

use crate::store::{Store, StoreError};

const RSSI: RangeInclusive<i64> = -100..=-20;
const ENTER_SECONDS: RangeInclusive<i64> = 1..=60;
const LEAVE_SECONDS: RangeInclusive<i64> = 5..=3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub enter_rssi: i64,
    pub enter_seconds: i64,
    pub leave_rssi: i64,
    pub leave_seconds: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enter_rssi: -70,
            enter_seconds: 5,
            leave_rssi: -80,
            leave_seconds: 60,
        }
    }
}

impl Settings {
    /// The message is meant to be shown to the operator.
    pub fn validate(&self) -> Result<(), String> {
        let check = |name: &str, value: i64, allowed: RangeInclusive<i64>, unit: &str| {
            if allowed.contains(&value) {
                Ok(())
            } else {
                Err(format!(
                    "{name} must be between {} and {} {unit}",
                    allowed.start(),
                    allowed.end()
                ))
            }
        };
        check("Enter signal", self.enter_rssi, RSSI, "dBm")?;
        check("Enter time", self.enter_seconds, ENTER_SECONDS, "seconds")?;
        check("Leave signal", self.leave_rssi, RSSI, "dBm")?;
        check("Leave time", self.leave_seconds, LEAVE_SECONDS, "seconds")?;
        if self.leave_rssi >= self.enter_rssi {
            return Err("Leave signal must be lower than enter signal".into());
        }
        Ok(())
    }

    /// Stored values, or the defaults if they are missing or no longer valid.
    pub(super) fn load(store: &Store) -> Result<Self, StoreError> {
        let read = |key: &str, default: i64| -> Result<i64, StoreError> {
            Ok(store
                .setting(key)?
                .and_then(|v| v.parse().ok())
                .unwrap_or(default))
        };
        let d = Self::default();
        let loaded = Self {
            enter_rssi: read("enter_rssi", d.enter_rssi)?,
            enter_seconds: read("enter_seconds", d.enter_seconds)?,
            leave_rssi: read("leave_rssi", d.leave_rssi)?,
            leave_seconds: read("leave_seconds", d.leave_seconds)?,
        };
        Ok(if loaded.validate().is_ok() { loaded } else { d })
    }

    pub(super) fn save(&self, store: &mut Store, now: DateTime<Utc>) -> Result<(), StoreError> {
        store.transaction(|w| {
            w.set_setting("enter_rssi", &self.enter_rssi.to_string(), now)?;
            w.set_setting("enter_seconds", &self.enter_seconds.to_string(), now)?;
            w.set_setting("leave_rssi", &self.leave_rssi.to_string(), now)?;
            w.set_setting("leave_seconds", &self.leave_seconds.to_string(), now)
        })
    }
}
