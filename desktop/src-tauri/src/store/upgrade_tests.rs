//! The move from schema 1 to schema 2 (spec section 11).

use super::*;

/// The schema version 1 shipped with, made from today's by leaving out what
/// version 2 added.
fn version_1() -> String {
    let start = SCHEMA.find(",\n  key_adv").unwrap();
    let end = start + SCHEMA[start..].find("\n);").unwrap();
    let mut sql = SCHEMA.to_string();
    sql.replace_range(start..end, "");
    sql.replace(",'invalid_seen'", "")
}

const HISTORY: &str = "
INSERT INTO users VALUES ('u1','Ana','2026-12-01T00:00:00.000Z'),
                         ('u2','Ben','2026-12-01T00:00:00.000Z');
INSERT INTO devices VALUES
  ('000000000001','u1','aaaaaaaa','active','2026-12-01T00:00:00.000Z',NULL,NULL),
  ('000000000002','u2','bbbbbbbb','conflict','2026-12-01T00:00:00.000Z',NULL,NULL);
INSERT INTO events VALUES
  ('e1',NULL,'scan_started',NULL,'2026-12-01T08:00:00.000Z'),
  ('e2','000000000001','enter',-60,'2026-12-01T08:00:05.000Z');
INSERT INTO app_state VALUES ('last_alive_at','2026-12-01T09:00:00.000Z');
INSERT INTO settings VALUES ('leave_seconds','60','2026-12-01T00:00:00.000Z'),
                            ('device_limit','1200','2026-12-01T00:00:00.000Z');
";

#[test]
fn upgrading_backs_up_keeps_history_and_blacklists_live_phones() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(DATABASE_FILE);
    {
        let old = Connection::open(&path).unwrap();
        old.pragma_update(None, "journal_mode", "WAL").unwrap();
        old.execute_batch(&version_1()).unwrap();
        old.execute_batch(HISTORY).unwrap();
        old.pragma_update(None, "user_version", 1).unwrap();
    }

    let store = Store::open(&path).unwrap();
    assert_eq!(user_version(store.connection()).unwrap(), 2);
    for id in ["000000000001", "000000000002"] {
        let device = store.device(id).unwrap().unwrap();
        assert_eq!(device.status, DeviceStatus::Blacklisted);
        assert!(device.keys.is_none());
    }
    let events: Vec<String> = store
        .connection()
        .prepare("SELECT type FROM events ORDER BY rowid")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(rusqlite::Result::unwrap)
        .collect();
    assert_eq!(
        events,
        [
            "scan_started",
            "enter",
            "scan_stopped",
            "blacklisted",
            "blacklisted"
        ]
    );
    // The visit ends when the app was last alive, not at the upgrade.
    let visits = store.visits(&Default::default(), 10, 0).unwrap();
    assert_eq!(
        format_time(visits[0].left.unwrap()),
        "2026-12-01T09:00:00.000Z"
    );
    assert_eq!(
        store.setting("leave_seconds").unwrap().as_deref(),
        Some("180")
    );
    assert_eq!(
        store.setting("device_limit").unwrap().as_deref(),
        Some("1200")
    );

    let backups: Vec<_> = std::fs::read_dir(folder.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().contains("v1-backup"))
        .collect();
    assert_eq!(backups.len(), 1);
    let backup = Connection::open(&backups[0]).unwrap();
    assert_eq!(user_version(&backup).unwrap(), 1);
    let live: i64 = backup
        .query_row(
            "SELECT count(*) FROM devices WHERE status != 'blacklisted'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(live, 2);

    // Opening again changes nothing.
    drop(store);
    Store::open(&path).unwrap();
}
