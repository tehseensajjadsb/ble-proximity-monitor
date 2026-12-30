//! SQLite access and migrations (spec section 11). All times are stored as UTC
//! in ISO 8601 with milliseconds; all IDs as lowercase hex.

pub mod queries;

use std::path::Path;

use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension as _, params};
use uuid::Uuid;

use crate::protocol::v2::{Keys, Status};

pub const DATABASE_FILE: &str = "master.db";

const SCHEMA_VERSION: i64 = 2;

const SCHEMA: &str = "
CREATE TABLE users (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL,
  created_at  TEXT NOT NULL
);

CREATE TABLE devices (
  id              TEXT PRIMARY KEY,
  user_id         TEXT NOT NULL REFERENCES users(id),
  instance_id     TEXT,
  status          TEXT NOT NULL CHECK (status IN ('pending','active','conflict','blacklisted')),
  created_at      TEXT NOT NULL,
  blacklisted_at  TEXT,
  last_seen_at    TEXT,
  key_adv          BLOB,
  key_status       BLOB,
  status_counter   INTEGER NOT NULL DEFAULT 0,
  last_slot        INTEGER,
  delivered_status TEXT
);

CREATE UNIQUE INDEX one_live_device ON devices(user_id)
  WHERE status IN ('active','conflict');

CREATE TABLE events (
  id         TEXT PRIMARY KEY,
  device_id  TEXT REFERENCES devices(id),
  type       TEXT NOT NULL CHECK (type IN (
               'registered','enter','leave','conflict',
               'blacklisted','blacklisted_seen','invalid_seen',
               'scan_started','scan_stopped')),
  rssi       INTEGER,
  at         TEXT NOT NULL
);

CREATE INDEX events_by_time ON events(at);
CREATE INDEX events_by_device ON events(device_id, at);

CREATE TABLE settings (
  key         TEXT PRIMARY KEY,
  value       TEXT NOT NULL,
  updated_at  TEXT NOT NULL
);

CREATE TABLE app_state (
  key    TEXT PRIMARY KEY,
  value  TEXT NOT NULL
);
";

/// Version 1 to 2. SQLite cannot change a `CHECK`, so `events` is rebuilt with
/// its row order kept.
const UPGRADE_TABLES: &str = "
ALTER TABLE devices ADD COLUMN key_adv BLOB;
ALTER TABLE devices ADD COLUMN key_status BLOB;
ALTER TABLE devices ADD COLUMN status_counter INTEGER NOT NULL DEFAULT 0;
ALTER TABLE devices ADD COLUMN last_slot INTEGER;
ALTER TABLE devices ADD COLUMN delivered_status TEXT;

CREATE TABLE events_new (
  id         TEXT PRIMARY KEY,
  device_id  TEXT REFERENCES devices(id),
  type       TEXT NOT NULL CHECK (type IN (
               'registered','enter','leave','conflict',
               'blacklisted','blacklisted_seen','invalid_seen',
               'scan_started','scan_stopped')),
  rssi       INTEGER,
  at         TEXT NOT NULL
);
INSERT INTO events_new (rowid, id, device_id, type, rssi, at)
  SELECT rowid, id, device_id, type, rssi, at FROM events ORDER BY rowid;
DROP TABLE events;
ALTER TABLE events_new RENAME TO events;
CREATE INDEX events_by_time ON events(at);
CREATE INDEX events_by_device ON events(device_id, at);
";

/// Old defaults that version 2 replaces, where the operator still has them.
const UPGRADE_SETTINGS: &str = "
UPDATE settings SET value = '180' WHERE key = 'leave_seconds' AND value = '60';
UPDATE settings SET value = '5000' WHERE key = 'device_limit' AND value = '500';
";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("the database was made by a newer version of this app (schema {0})")]
    NewerSchema(i64),
    #[error("could not back up the database before upgrading it: {0}")]
    Backup(String),
}

pub type Result<T> = std::result::Result<T, StoreError>;

pub fn format_time(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn parse_time(text: &str) -> rusqlite::Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text)
        .map(|t| t.with_timezone(&Utc))
        .map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceStatus {
    Pending,
    Active,
    Conflict,
    Blacklisted,
}

impl DeviceStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Active => "active",
            Self::Conflict => "conflict",
            Self::Blacklisted => "blacklisted",
        }
    }

    fn parse(text: &str) -> Self {
        // The CHECK constraint allows only these four values.
        match text {
            "pending" => Self::Pending,
            "active" => Self::Active,
            "conflict" => Self::Conflict,
            _ => Self::Blacklisted,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventType {
    Registered,
    Enter,
    Leave,
    Conflict,
    Blacklisted,
    BlacklistedSeen,
    InvalidSeen,
    ScanStarted,
    ScanStopped,
}

impl EventType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Registered => "registered",
            Self::Enter => "enter",
            Self::Leave => "leave",
            Self::Conflict => "conflict",
            Self::Blacklisted => "blacklisted",
            Self::BlacklistedSeen => "blacklisted_seen",
            Self::InvalidSeen => "invalid_seen",
            Self::ScanStarted => "scan_started",
            Self::ScanStopped => "scan_stopped",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// 12 lowercase hex characters.
    pub id: String,
    pub user_id: String,
    /// 8 lowercase hex characters, once heard.
    pub instance_id: Option<String>,
    pub status: DeviceStatus,
    pub created_at: DateTime<Utc>,
    pub blacklisted_at: Option<DateTime<Utc>>,
    pub last_seen_at: Option<DateTime<Utc>>,
    /// `None` for a pending or version 1 device. Kept after blacklisting.
    pub keys: Option<Keys>,
    /// The newest 15-minute slot accepted from this device.
    pub last_slot: Option<u32>,
    /// The last status the phone acknowledged.
    pub delivered: Option<Status>,
}

const DEVICE_COLUMNS: &str = "id, user_id, instance_id, status, created_at, blacklisted_at,
    last_seen_at, key_adv, key_status, last_slot, delivered_status";

fn status_name(status: Status) -> &'static str {
    match status {
        Status::Active => "active",
        Status::Replaced => "replaced",
    }
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        if user_version(&conn)? == 1 {
            back_up(&conn, path)?;
        }
        Self::prepare(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        match user_version(&conn)? {
            SCHEMA_VERSION => {}
            0 => {
                let tx = conn.transaction()?;
                tx.execute_batch(SCHEMA)?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
                tx.commit()?;
            }
            1 => upgrade_from_1(&mut conn, Utc::now())?,
            newer => return Err(StoreError::NewerSchema(newer)),
        }
        // A query per sighting, so prepared statements are worth keeping.
        conn.set_prepared_statement_cache_capacity(32);
        Ok(Self { conn })
    }

    /// Runs `work` so that all of its changes are saved, or none.
    pub fn transaction<T>(&mut self, work: impl FnOnce(&Writer<'_>) -> Result<T>) -> Result<T> {
        let tx = self.conn.transaction()?;
        let value = work(&Writer(&tx))?;
        tx.commit()?;
        Ok(value)
    }

    /// For single statements, which are atomic on their own.
    pub fn writer(&self) -> Writer<'_> {
        Writer(&self.conn)
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn device(&self, id: &str) -> Result<Option<Device>> {
        let sql = format!("SELECT {DEVICE_COLUMNS} FROM devices WHERE id = ?1");
        let mut statement = self.conn.prepare_cached(&sql)?;
        Ok(statement.query_row([id], device_from_row).optional()?)
    }

    /// The user's active or conflicted device.
    pub fn live_device(&self, user_id: &str) -> Result<Option<Device>> {
        let sql = format!(
            "SELECT {DEVICE_COLUMNS} FROM devices
             WHERE user_id = ?1 AND status IN ('active','conflict')"
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        Ok(statement.query_row([user_id], device_from_row).optional()?)
    }

    /// The newest event of this kind for a device.
    pub fn last_event_at(&self, device_id: &str, kind: EventType) -> Result<Option<DateTime<Utc>>> {
        Ok(self
            .conn
            .query_row(
                "SELECT at FROM events WHERE device_id = ?1 AND type = ?2
                 ORDER BY rowid DESC LIMIT 1",
                params![device_id, kind.as_str()],
                |r| parse_time(&r.get::<_, String>(0)?),
            )
            .optional()?)
    }

    /// When a registration of this user's replaced the device blacklisted at
    /// `at`, if one did. `None` for "Block now".
    pub fn replaced_by_registration(&self, user_id: &str, at: DateTime<Utc>) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM events e JOIN devices d ON d.id = e.device_id
             WHERE d.user_id = ?1 AND e.type = 'registered' AND e.at = ?2)",
            params![user_id, format_time(at)],
            |r| r.get(0),
        )?)
    }

    /// Counts up and saves, so that no counter is ever sent twice.
    pub fn next_status_counter(&self, device_id: &str) -> Result<u32> {
        Ok(self.conn.query_row(
            "UPDATE devices SET status_counter = status_counter + 1 WHERE id = ?1
             RETURNING status_counter",
            [device_id],
            |r| r.get(0),
        )?)
    }

    pub fn user_exists(&self, id: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM users WHERE id = ?1)",
            [id],
            |r| r.get(0),
        )?)
    }

    pub fn app_state(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM app_state WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    /// The type and time of the newest `scan_started` or `scan_stopped`.
    pub fn latest_scan_event(&self) -> Result<Option<(EventType, DateTime<Utc>)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT type, at FROM events WHERE type IN ('scan_started','scan_stopped')
                 ORDER BY rowid DESC LIMIT 1",
                [],
                |r| {
                    let kind = if r.get::<_, String>(0)? == "scan_started" {
                        EventType::ScanStarted
                    } else {
                        EventType::ScanStopped
                    };
                    Ok((kind, parse_time(&r.get::<_, String>(1)?)?))
                },
            )
            .optional()?)
    }

    pub fn has_event(&self, device_id: &str, kind: EventType) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM events WHERE device_id = ?1 AND type = ?2)",
            params![device_id, kind.as_str()],
            |r| r.get(0),
        )?)
    }
}

fn user_version(conn: &Connection) -> Result<i64> {
    Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
}

/// A complete copy beside the database, made before anything is changed.
fn back_up(conn: &Connection, path: &Path) -> Result<()> {
    let stamp = Utc::now().format("%Y%m%dT%H%M%S%3fZ");
    let copy = path.with_extension(format!("v1-backup-{stamp}.db"));
    let copy = copy
        .to_str()
        .ok_or_else(|| StoreError::Backup("the folder name is not readable".into()))?;
    conn.execute("VACUUM INTO ?1", [copy])
        .map_err(|e| StoreError::Backup(e.to_string()))?;
    Ok(())
}

/// All in one transaction. Users, devices and events are all kept; every live
/// phone is blacklisted, as version 1 phones are no longer accepted.
fn upgrade_from_1(conn: &mut Connection, now: DateTime<Utc>) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(UPGRADE_TABLES)?;
    {
        let writer = Writer(&tx);
        // A scan a crash left open ends when the app was last alive, before the
        // blacklisting below, or visits would seem to last until now.
        let open: bool = tx
            .query_row(
                "SELECT type = 'scan_started' FROM events
                 WHERE type IN ('scan_started','scan_stopped') ORDER BY rowid DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(false);
        if open {
            let at: String = tx.query_row(
                "SELECT max(at) FROM (
                   SELECT value AS at FROM app_state WHERE key = 'last_alive_at'
                   UNION ALL SELECT at FROM events WHERE type = 'scan_started')",
                [],
                |r| r.get(0),
            )?;
            writer.add_event(EventType::ScanStopped, None, None, parse_time(&at)?)?;
        }
        let live: Vec<String> = tx
            .prepare("SELECT id FROM devices WHERE status IN ('active','conflict')")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for id in live {
            writer.blacklist_device(&id, now)?;
            writer.add_event(EventType::Blacklisted, Some(&id), None, now)?;
        }
    }
    tx.execute_batch(UPGRADE_SETTINGS)?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}

fn device_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Device> {
    let time = |i: usize| -> rusqlite::Result<Option<DateTime<Utc>>> {
        row.get::<_, Option<String>>(i)?
            .map(|t| parse_time(&t))
            .transpose()
    };
    Ok(Device {
        id: row.get(0)?,
        user_id: row.get(1)?,
        instance_id: row.get(2)?,
        status: DeviceStatus::parse(&row.get::<_, String>(3)?),
        created_at: parse_time(&row.get::<_, String>(4)?)?,
        blacklisted_at: time(5)?,
        last_seen_at: time(6)?,
        keys: match (row.get(7)?, row.get(8)?) {
            (Some(adv), Some(status)) => Some(Keys { adv, status }),
            _ => None,
        },
        last_slot: row.get(9)?,
        delivered: match row.get::<_, Option<String>>(10)?.as_deref() {
            Some("active") => Some(Status::Active),
            Some("replaced") => Some(Status::Replaced),
            _ => None,
        },
    })
}

/// Changes to the database, inside a transaction or not. There is
/// deliberately no way to change or delete an event.
pub struct Writer<'a>(&'a Connection);

impl Writer<'_> {
    pub fn add_user(&self, name: &str, now: DateTime<Utc>) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        self.0.execute(
            "INSERT INTO users (id, name, created_at) VALUES (?1, ?2, ?3)",
            params![id, name, format_time(now)],
        )?;
        Ok(id)
    }

    pub fn rename_user(&self, id: &str, name: &str) -> Result<()> {
        self.0.execute(
            "UPDATE users SET name = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        Ok(())
    }

    pub fn add_pending_device(&self, id: &str, user_id: &str, now: DateTime<Utc>) -> Result<()> {
        self.0.execute(
            "INSERT INTO devices (id, user_id, status, created_at) VALUES (?1, ?2, 'pending', ?3)",
            params![id, user_id, format_time(now)],
        )?;
        Ok(())
    }

    /// Removes pending rows only; other devices are kept for ever.
    pub fn delete_pending_devices(&self) -> Result<()> {
        self.0
            .execute("DELETE FROM devices WHERE status = 'pending'", [])?;
        Ok(())
    }

    pub fn activate_device(&self, id: &str, keys: &Keys, now: DateTime<Utc>) -> Result<()> {
        self.0.execute(
            "UPDATE devices SET status = 'active', key_adv = ?2, key_status = ?3,
             last_seen_at = ?4 WHERE id = ?1",
            params![id, keys.adv, keys.status, format_time(now)],
        )?;
        Ok(())
    }

    pub fn set_last_slot(&self, id: &str, slot: u32) -> Result<()> {
        self.0
            .prepare_cached("UPDATE devices SET last_slot = ?2 WHERE id = ?1")?
            .execute(params![id, slot])?;
        Ok(())
    }

    pub fn set_delivered(&self, id: &str, status: Status) -> Result<()> {
        self.0.execute(
            "UPDATE devices SET delivered_status = ?2 WHERE id = ?1",
            params![id, status_name(status)],
        )?;
        Ok(())
    }

    pub fn set_device_status(&self, id: &str, status: DeviceStatus) -> Result<()> {
        self.0.execute(
            "UPDATE devices SET status = ?2 WHERE id = ?1",
            params![id, status.as_str()],
        )?;
        Ok(())
    }

    pub fn blacklist_device(&self, id: &str, now: DateTime<Utc>) -> Result<()> {
        self.0.execute(
            "UPDATE devices SET status = 'blacklisted', blacklisted_at = ?2 WHERE id = ?1",
            params![id, format_time(now)],
        )?;
        Ok(())
    }

    pub fn set_last_seen(&self, id: &str, at: DateTime<Utc>) -> Result<()> {
        self.0
            .prepare_cached("UPDATE devices SET last_seen_at = ?2 WHERE id = ?1")?
            .execute(params![id, format_time(at)])?;
        Ok(())
    }

    pub fn add_event(
        &self,
        kind: EventType,
        device_id: Option<&str>,
        rssi: Option<i16>,
        at: DateTime<Utc>,
    ) -> Result<()> {
        self.0.execute(
            "INSERT INTO events (id, device_id, type, rssi, at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                Uuid::new_v4().to_string(),
                device_id,
                kind.as_str(),
                rssi,
                format_time(at)
            ],
        )?;
        Ok(())
    }

    pub fn set_app_state(&self, key: &str, value: &str) -> Result<()> {
        self.0.execute(
            "INSERT INTO app_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn set_setting(&self, key: &str, value: &str, now: DateTime<Utc>) -> Result<()> {
        self.0.execute(
            "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, format_time(now)],
        )?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "upgrade_tests.rs"]
mod upgrade_tests;
