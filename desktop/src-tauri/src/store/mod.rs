//! SQLite access and migrations (spec section 11). All times are stored as UTC
//! in ISO 8601 with milliseconds; all IDs as lowercase hex.

pub mod queries;

use std::path::Path;

use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension as _, params};
use uuid::Uuid;

pub const DATABASE_FILE: &str = "master.db";

const SCHEMA_VERSION: i64 = 1;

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
  last_seen_at    TEXT
);

CREATE UNIQUE INDEX one_live_device ON devices(user_id)
  WHERE status IN ('active','conflict');

CREATE TABLE events (
  id         TEXT PRIMARY KEY,
  device_id  TEXT REFERENCES devices(id),
  type       TEXT NOT NULL CHECK (type IN (
               'registered','enter','leave','conflict',
               'blacklisted','blacklisted_seen',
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

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("the database was made by a newer version of this app (schema {0})")]
    NewerSchema(i64),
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
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(StoreError::NewerSchema(version));
        }
        if version < SCHEMA_VERSION {
            let tx = conn.transaction()?;
            tx.execute_batch(SCHEMA)?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            tx.commit()?;
        }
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
        Ok(self
            .conn
            .query_row(
                "SELECT id, user_id, instance_id, status, created_at, blacklisted_at, last_seen_at
                 FROM devices WHERE id = ?1",
                [id],
                device_from_row,
            )
            .optional()?)
    }

    /// The user's active or conflicted device.
    pub fn live_device(&self, user_id: &str) -> Result<Option<Device>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, user_id, instance_id, status, created_at, blacklisted_at, last_seen_at
                 FROM devices WHERE user_id = ?1 AND status IN ('active','conflict')",
                [user_id],
                device_from_row,
            )
            .optional()?)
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

    pub fn activate_device(&self, id: &str, instance_id: &str, now: DateTime<Utc>) -> Result<()> {
        self.0.execute(
            "UPDATE devices SET status = 'active', instance_id = ?2, last_seen_at = ?3
             WHERE id = ?1",
            params![id, instance_id, format_time(now)],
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
        self.0.execute(
            "UPDATE devices SET last_seen_at = ?2 WHERE id = ?1",
            params![id, format_time(at)],
        )?;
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
