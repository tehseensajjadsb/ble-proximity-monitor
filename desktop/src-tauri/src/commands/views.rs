//! Data as the screens receive it. Times are UTC in ISO 8601; the screens
//! convert them to local time.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::engine::clock::Clock;
use crate::engine::{Engine, Result, Settings, UserState};
use crate::store::queries::{AlertKind, VisitFilter, VisitStatus};
use crate::store::{DeviceStatus, format_time};

/// The most rows one page may ask for.
const PAGE_LIMIT: u32 = 500;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LiveRow {
    pub user_id: String,
    pub name: String,
    pub state: &'static str,
    pub rssi: Option<i16>,
    pub last_heard: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    pub id: String,
    pub status: &'static str,
    pub created_at: String,
    pub blacklisted_at: Option<String>,
    pub last_seen_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserView {
    pub id: String,
    pub name: String,
    /// Current and past, newest first.
    pub devices: Vec<DeviceView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VisitView {
    pub user_id: String,
    pub name: String,
    pub entered: String,
    pub left: Option<String>,
    pub status: &'static str,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisitQuery {
    pub user_id: Option<String>,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub limit: u32,
    pub offset: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertView {
    pub kind: &'static str,
    pub name: String,
    pub device_id: String,
    pub at: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub enter_rssi: i64,
    pub enter_seconds: i64,
    pub leave_rssi: i64,
    pub leave_seconds: i64,
    pub device_limit: i64,
}

impl From<Settings> for SettingsView {
    fn from(s: Settings) -> Self {
        Self {
            enter_rssi: s.enter_rssi,
            enter_seconds: s.enter_seconds,
            leave_rssi: s.leave_rssi,
            leave_seconds: s.leave_seconds,
            device_limit: s.device_limit,
        }
    }
}

impl From<SettingsView> for Settings {
    fn from(s: SettingsView) -> Self {
        Self {
            enter_rssi: s.enter_rssi,
            enter_seconds: s.enter_seconds,
            leave_rssi: s.leave_rssi,
            leave_seconds: s.leave_seconds,
            device_limit: s.device_limit,
        }
    }
}

pub fn live<C: Clock>(engine: &Engine<C>) -> Result<Vec<LiveRow>> {
    Ok(engine
        .live()?
        .into_iter()
        .map(|row| LiveRow {
            user_id: row.user_id,
            name: row.name,
            state: match row.state {
                UserState::Present => "present",
                UserState::Away => "away",
                UserState::ClockWrong => "clockWrong",
                UserState::NoPhone => "noPhone",
            },
            rssi: row.rssi,
            last_heard: row.last_heard.map(format_time),
        })
        .collect())
}

pub fn users<C: Clock>(engine: &Engine<C>) -> Result<Vec<UserView>> {
    let store = engine.store();
    store
        .users()?
        .into_iter()
        .map(|user| {
            let devices = store
                .devices_of(&user.id)?
                .into_iter()
                .map(|d| DeviceView {
                    id: d.id,
                    status: match d.status {
                        DeviceStatus::Pending => "pending",
                        DeviceStatus::Active => "active",
                        DeviceStatus::Conflict => "conflict",
                        DeviceStatus::Blacklisted => "blacklisted",
                    },
                    created_at: format_time(d.created_at),
                    blacklisted_at: d.blacklisted_at.map(format_time),
                    last_seen_at: d.last_seen_at.map(format_time),
                })
                .collect();
            Ok(UserView {
                id: user.id,
                name: user.name,
                devices,
            })
        })
        .collect()
}

pub fn visits<C: Clock>(engine: &Engine<C>, query: VisitQuery) -> Result<Vec<VisitView>> {
    let filter = VisitFilter {
        user_id: query.user_id,
        from: query.from,
        to: query.to,
    };
    let rows = engine
        .store()
        .visits(&filter, query.limit.min(PAGE_LIMIT), query.offset)?;
    Ok(rows
        .into_iter()
        .map(|v| VisitView {
            user_id: v.user_id,
            name: v.user_name,
            entered: format_time(v.entered),
            left: v.left.map(format_time),
            status: match v.status {
                VisitStatus::Complete => "complete",
                VisitStatus::HereNow => "hereNow",
                VisitStatus::Interrupted => "interrupted",
            },
        })
        .collect())
}

pub fn alerts<C: Clock>(engine: &Engine<C>, limit: u32, offset: u32) -> Result<Vec<AlertView>> {
    Ok(engine
        .store()
        .alerts(limit.min(PAGE_LIMIT), offset)?
        .into_iter()
        .map(|a| AlertView {
            kind: match a.kind {
                AlertKind::Conflict => "conflict",
                AlertKind::BlacklistedSeen => "blacklistedSeen",
                AlertKind::Invalid => "invalidSeen",
            },
            name: a.user_name,
            device_id: a.device_id,
            at: format_time(a.at),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::clock::FakeClock;
    use crate::store::Store;

    #[test]
    fn screens_get_camel_case_names_and_utc_text() {
        let clock = FakeClock::new(DateTime::from_timestamp(1_800_000_000, 0).unwrap());
        let mut engine = Engine::new(Store::open_in_memory().unwrap(), clock).unwrap();
        let user = engine.add_user("Ana").unwrap();
        engine.start_registration(&user).unwrap();

        let json = serde_json::to_value(live(&engine).unwrap()).unwrap();
        assert_eq!(json[0]["userId"], user.as_str());
        assert_eq!(json[0]["state"], "noPhone");
        assert!(json[0]["lastHeard"].is_null());

        let json = serde_json::to_value(users(&engine).unwrap()).unwrap();
        assert_eq!(json[0]["devices"][0]["status"], "pending");
        assert_eq!(
            json[0]["devices"][0]["createdAt"],
            "2027-01-15T08:00:00.000Z"
        );

        let query: VisitQuery = serde_json::from_str(
            r#"{"userId":null,"from":"2027-01-15T00:00:00.000Z","to":null,"limit":50,"offset":0}"#,
        )
        .unwrap();
        assert!(visits(&engine, query).unwrap().is_empty());
        assert!(alerts(&engine, 10, 0).unwrap().is_empty());
        let settings = serde_json::to_value(SettingsView::from(engine.settings())).unwrap();
        assert_eq!(settings["leaveSeconds"], 180);
    }
}
