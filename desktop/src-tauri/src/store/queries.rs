//! Read-only views for the screens: users, visits and alerts.

use chrono::{DateTime, Utc};
use rusqlite::{params, types::Type};

use super::{DEVICE_COLUMNS, Device, Result, Store, device_from_row, format_time, parse_time};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisitStatus {
    Complete,
    HereNow,
    Interrupted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visit {
    pub user_id: String,
    pub user_name: String,
    pub entered: DateTime<Utc>,
    /// `None` while the user is still present.
    pub left: Option<DateTime<Utc>>,
    pub status: VisitStatus,
}

#[derive(Debug, Clone, Default)]
pub struct VisitFilter {
    pub user_id: Option<String>,
    /// Visits entered at or after this time.
    pub from: Option<DateTime<Utc>>,
    /// Visits entered before this time.
    pub to: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertKind {
    Conflict,
    BlacklistedSeen,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub kind: AlertKind,
    pub user_name: String,
    pub device_id: String,
    pub at: DateTime<Utc>,
}

impl Store {
    pub fn users(&self) -> Result<Vec<User>> {
        let mut statement = self
            .connection()
            .prepare("SELECT id, name FROM users ORDER BY name COLLATE NOCASE, created_at")?;
        let users = statement.query_map([], |r| {
            Ok(User {
                id: r.get(0)?,
                name: r.get(1)?,
            })
        })?;
        Ok(users.collect::<rusqlite::Result<_>>()?)
    }

    /// Current and past IDs, newest first.
    pub fn devices_of(&self, user_id: &str) -> Result<Vec<Device>> {
        let mut statement = self.connection().prepare(&format!(
            "SELECT {DEVICE_COLUMNS} FROM devices WHERE user_id = ?1 ORDER BY rowid DESC"
        ))?;
        let devices = statement.query_map([user_id], device_from_row)?;
        Ok(devices.collect::<rusqlite::Result<_>>()?)
    }

    /// One page of visits, newest first. A visit ends at the first later
    /// `leave`, `conflict` or `blacklisted` for its device, or `scan_stopped`.
    /// "Later" means written later, so a corrected clock cannot reorder them.
    pub fn visits(&self, filter: &VisitFilter, limit: u32, offset: u32) -> Result<Vec<Visit>> {
        let mut statement = self.connection().prepare(
            // The page is chosen first, so that only its visits are searched
            // for their ends.
            "WITH page AS (
               SELECT e.rowid AS entry, e.device_id, e.at, u.id AS user_id, u.name
               FROM events e
               JOIN devices d ON d.id = e.device_id
               JOIN users u ON u.id = d.user_id
               WHERE e.type = 'enter'
                 AND (?1 IS NULL OR u.id = ?1)
                 AND (?2 IS NULL OR e.at >= ?2)
                 AND (?3 IS NULL OR e.at < ?3)
               ORDER BY e.at DESC, e.rowid DESC
               LIMIT ?4 OFFSET ?5)
             SELECT p.user_id, p.name, p.at, x.type, x.at
             FROM page p
             LEFT JOIN events x ON x.rowid = (
               SELECT y.rowid FROM events y
               WHERE y.rowid > p.entry AND (y.type = 'scan_stopped' OR
                 (y.device_id = p.device_id AND y.type IN ('leave','conflict','blacklisted')))
               ORDER BY y.rowid LIMIT 1)
             ORDER BY p.at DESC, p.entry DESC",
        )?;
        let rows = statement.query_map(
            params![
                filter.user_id,
                filter.from.map(format_time),
                filter.to.map(format_time),
                limit,
                offset
            ],
            |r| {
                let end: Option<String> = r.get(3)?;
                let left: Option<String> = r.get(4)?;
                Ok(Visit {
                    user_id: r.get(0)?,
                    user_name: r.get(1)?,
                    entered: parse_time(&r.get::<_, String>(2)?)?,
                    left: left.map(|t| parse_time(&t)).transpose()?,
                    status: match end.as_deref() {
                        None => VisitStatus::HereNow,
                        Some("leave") => VisitStatus::Complete,
                        Some(_) => VisitStatus::Interrupted,
                    },
                })
            },
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Invalid broadcasts, blacklisted phones that were heard and old conflicts,
    /// newest first.
    pub fn alerts(&self, limit: u32, offset: u32) -> Result<Vec<Alert>> {
        let mut statement = self.connection().prepare(
            "SELECT e.type, u.name, d.id, e.at
             FROM events e
             JOIN devices d ON d.id = e.device_id
             JOIN users u ON u.id = d.user_id
             WHERE e.type IN ('conflict','blacklisted_seen','invalid_seen')
             ORDER BY e.rowid DESC LIMIT ?1 OFFSET ?2",
        )?;
        let rows = statement.query_map(params![limit, offset], |r| {
            let kind = match r.get::<_, String>(0)?.as_str() {
                "conflict" => AlertKind::Conflict,
                "blacklisted_seen" => AlertKind::BlacklistedSeen,
                "invalid_seen" => AlertKind::Invalid,
                _ => {
                    return Err(rusqlite::Error::InvalidColumnType(
                        0,
                        "type".into(),
                        Type::Text,
                    ));
                }
            };
            Ok(Alert {
                kind,
                user_name: r.get(1)?,
                device_id: r.get(2)?,
                at: parse_time(&r.get::<_, String>(3)?)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
