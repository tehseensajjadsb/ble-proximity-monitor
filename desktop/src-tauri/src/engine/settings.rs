//! The presence settings (spec section 9), and the Bluetooth device list limit.

use std::ops::RangeInclusive;

use chrono::{DateTime, Utc};

use crate::store::{Store, StoreError};

const RSSI: RangeInclusive<i64> = -100..=-20;
const ENTER_SECONDS: RangeInclusive<i64> = 1..=60;
const LEAVE_SECONDS: RangeInclusive<i64> = 5..=3600;
const DEVICE_LIMIT: RangeInclusive<i64> = 50..=5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub enter_rssi: i64,
    pub enter_seconds: i64,
    pub leave_rssi: i64,
    pub leave_seconds: i64,
    /// How many nearby Bluetooth devices, of any kind, are held in memory
    /// before the list is emptied. Read when the app starts.
    pub device_limit: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enter_rssi: -70,
            enter_seconds: 5,
            leave_rssi: -80,
            leave_seconds: 180,
            device_limit: 5000,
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
        check("Device limit", self.device_limit, DEVICE_LIMIT, "devices")?;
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
            device_limit: read("device_limit", d.device_limit)?,
        };
        Ok(if loaded.validate().is_ok() { loaded } else { d })
    }

    pub(super) fn save(&self, store: &mut Store, now: DateTime<Utc>) -> Result<(), StoreError> {
        store.transaction(|w| {
            w.set_setting("enter_rssi", &self.enter_rssi.to_string(), now)?;
            w.set_setting("enter_seconds", &self.enter_seconds.to_string(), now)?;
            w.set_setting("leave_rssi", &self.leave_rssi.to_string(), now)?;
            w.set_setting("leave_seconds", &self.leave_seconds.to_string(), now)?;
            w.set_setting("device_limit", &self.device_limit.to_string(), now)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_limit_is_checked_and_kept() {
        let mut store = Store::open_in_memory().unwrap();
        assert_eq!(Settings::load(&store).unwrap().device_limit, 5000);
        let chosen = Settings {
            device_limit: 1200,
            ..Settings::default()
        };
        chosen.save(&mut store, DateTime::UNIX_EPOCH).unwrap();
        assert_eq!(Settings::load(&store).unwrap(), chosen);
        for device_limit in [49, 5001] {
            let wrong = Settings {
                device_limit,
                ..chosen
            };
            assert!(wrong.validate().is_err(), "{device_limit}");
        }
    }
}
