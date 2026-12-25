//! Integration tests for the store repository API (in-memory + file DB).

use zk_store::{
    AttendanceFilter, AttendanceInsert, DeviceStatus, DeviceUpsert, Role, Store, StoreError,
};

fn record(user: &str, timestamp: &str, punch: u8) -> AttendanceInsert {
    AttendanceInsert {
        device_ip: "192.168.1.201".to_string(),
        device_port: 4370,
        user_id_on_device: user.to_string(),
        timestamp: timestamp.to_string(),
        status: 1,
        punch,
        source: "history".to_string(),
    }
}

#[test]
fn migrations_are_idempotent_and_versioned() {
    let store = Store::open_in_memory().unwrap();
    assert_eq!(
        store.schema_version().unwrap(),
        zk_store::migrations::latest_version()
    );

    // Reopening a file database must not re-apply or fail.
    let path = std::env::temp_dir().join(format!("zk-store-test-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let store = Store::open(&path).unwrap();
        store
            .create_user("admin", "hash", Role::Admin, "admin")
            .unwrap();
    }
    {
        let store = Store::open(&path).unwrap();
        assert_eq!(store.user_count().unwrap(), 1);
        assert_eq!(
            store.schema_version().unwrap(),
            zk_store::migrations::latest_version()
        );
    }
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(path.with_extension("db-wal"));
    let _ = std::fs::remove_file(path.with_extension("db-shm"));
}

#[test]
fn user_crud_and_uniqueness() {
    let store = Store::open_in_memory().unwrap();
    assert_eq!(store.user_count().unwrap(), 0);

    let admin = store
        .create_user("admin", "hash-a", Role::Admin, "admin")
        .unwrap();
    let viewer = store
        .create_user("viewer", "hash-v", Role::Viewer, "admin")
        .unwrap();
    assert_eq!(store.user_count().unwrap(), 2);
    assert_eq!(store.list_users().unwrap().len(), 2);
    assert_eq!(
        store.user_by_username("admin").unwrap().unwrap().id,
        admin.id
    );
    assert!(store.user_by_username("nobody").unwrap().is_none());

    // Duplicate username is a typed conflict, not a raw SQL error.
    let err = store
        .create_user("admin", "hash-x", Role::Viewer, "admin")
        .unwrap_err();
    assert!(matches!(err, StoreError::Conflict(_)), "got: {err}");

    // Password hashes never serialize.
    let json = serde_json::to_string(&admin).unwrap();
    assert!(!json.contains("hash-a"), "hash leaked in JSON: {json}");
    assert!(json.contains("\"role\":\"admin\""));

    assert!(store.delete_user(viewer.id).unwrap());
    assert!(!store.delete_user(viewer.id).unwrap());
    assert_eq!(store.user_count().unwrap(), 1);
}

#[test]
fn sessions_join_user_and_cascade_on_delete() {
    let store = Store::open_in_memory().unwrap();
    let user = store
        .create_user("admin", "hash", Role::Admin, "admin")
        .unwrap();
    store
        .create_session("token-hash", user.id, "2999-01-01T00:00:00Z", "admin")
        .unwrap();

    let (session, found) = store.session_user("token-hash").unwrap().unwrap();
    assert_eq!(session.user_id, user.id);
    assert_eq!(found.username, "admin");
    assert!(store.session_user("wrong-hash").unwrap().is_none());

    // Expired-session cleanup only removes expired rows.
    store
        .create_session("old-hash", user.id, "2000-01-01T00:00:00Z", "admin")
        .unwrap();
    assert_eq!(
        store
            .delete_expired_sessions("2026-01-01T00:00:00Z")
            .unwrap(),
        1
    );
    assert!(store.session_user("token-hash").unwrap().is_some());

    // Deleting the user cascades to sessions.
    store.delete_user(user.id).unwrap();
    assert!(store.session_user("token-hash").unwrap().is_none());
    assert!(!store.delete_session("token-hash").unwrap());
}

#[test]
fn api_key_lifecycle() {
    let store = Store::open_in_memory().unwrap();
    let key = store
        .create_api_key("payroll", "key-hash", Role::Viewer, "admin")
        .unwrap();
    assert_eq!(store.list_api_keys().unwrap().len(), 1);
    assert_eq!(
        store.api_key_by_hash("key-hash").unwrap().unwrap().id,
        key.id
    );

    store.touch_api_key(key.id, "api-key:payroll").unwrap();
    assert!(store
        .api_key_by_id(key.id)
        .unwrap()
        .unwrap()
        .last_used_at
        .is_some());

    // Revoked keys no longer authenticate but stay listed for audit.
    assert!(store.revoke_api_key(key.id, "admin").unwrap());
    assert!(!store.revoke_api_key(key.id, "admin").unwrap());
    assert!(store.api_key_by_hash("key-hash").unwrap().is_none());
    let listed = store.list_api_keys().unwrap();
    assert!(listed[0].revoked);
    let json = serde_json::to_string(&listed[0]).unwrap();
    assert!(!json.contains("key-hash"), "hash leaked in JSON: {json}");
}

#[test]
fn device_upsert_preserves_first_seen_and_known_fields() {
    let store = Store::open_in_memory().unwrap();
    store
        .upsert_device(
            &DeviceUpsert {
                ip: "192.168.1.201".to_string(),
                port: 4370,
                serial: Some("ABC123".to_string()),
                name: Some("Gate".to_string()),
                users_count: Some(42),
                ..Default::default()
            },
            "admin",
        )
        .unwrap();
    let first = store.list_devices().unwrap().remove(0);
    assert_eq!(first.serial.as_deref(), Some("ABC123"));
    assert_eq!(first.users_count, Some(42));

    // A later partial sighting refreshes counts but keeps identity data.
    store
        .upsert_device(
            &DeviceUpsert {
                ip: "192.168.1.201".to_string(),
                port: 4370,
                name: Some(String::new()),
                records_count: Some(1000),
                ..Default::default()
            },
            "admin",
        )
        .unwrap();
    let devices = store.list_devices().unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].first_seen, first.first_seen);
    assert_eq!(devices[0].name.as_deref(), Some("Gate"));
    assert_eq!(devices[0].records_count, Some(1000));
}

#[test]
fn employees_upsert_and_list() {
    let store = Store::open_in_memory().unwrap();
    let users = vec![
        ("1".to_string(), "An".to_string()),
        ("2".to_string(), "Binh".to_string()),
    ];
    assert_eq!(
        store
            .upsert_employees("192.168.1.201", 4370, &users, "admin")
            .unwrap(),
        2
    );
    // Rename one employee; the other must survive a partial list.
    store
        .upsert_employees(
            "192.168.1.201",
            4370,
            &[("1".to_string(), "An Nguyen".to_string())],
            "admin",
        )
        .unwrap();
    let employees = store.list_employees("192.168.1.201", 4370).unwrap();
    assert_eq!(employees.len(), 2);
    assert_eq!(employees[0].name, "An Nguyen");
    assert_eq!(employees[1].name, "Binh");
}

#[test]
fn attendance_dedup_filters_and_paging() {
    let store = Store::open_in_memory().unwrap();
    store
        .upsert_employees(
            "192.168.1.201",
            4370,
            &[("1".to_string(), "An".to_string())],
            "admin",
        )
        .unwrap();
    let batch = vec![
        record("1", "2026-12-01 07:59:00", 0),
        record("1", "2026-12-01 17:30:00", 1),
        record("2", "2026-12-02 08:01:00", 0),
    ];
    assert_eq!(store.insert_attendance(&batch, "admin").unwrap(), 3);
    // Re-downloading the same history inserts nothing new.
    assert_eq!(store.insert_attendance(&batch, "admin").unwrap(), 0);
    assert_eq!(store.attendance_count().unwrap(), 3);

    let (page, total) = store
        .list_attendance(&AttendanceFilter {
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(total, 3);
    // Newest first, employee name joined when known.
    assert_eq!(page[0].timestamp, "2026-12-02 08:01:00");
    assert_eq!(page[0].user_name, None);
    assert_eq!(page[1].user_name.as_deref(), Some("An"));

    let (page, total) = store
        .list_attendance(&AttendanceFilter {
            from: Some("2026-12-01 00:00:00".to_string()),
            to: Some("2026-12-01 23:59:59".to_string()),
            user_id_on_device: Some("1".to_string()),
            limit: 1,
            offset: 1,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(total, 2);
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].timestamp, "2026-12-01 07:59:00");
}

#[test]
fn audit_log_appends_and_pages() {
    let store = Store::open_in_memory().unwrap();
    store.audit("admin", "login", "ok").unwrap();
    store.audit("admin", "probe", "192.168.1.201:4370").unwrap();
    let (page, total) = store.list_audit(1, 0).unwrap();
    assert_eq!(total, 2);
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].action, "probe");
    let (page, _) = store.list_audit(10, 1).unwrap();
    assert_eq!(page[0].action, "login");
}

#[test]
fn device_status_transitions_and_sync_state() {
    let store = Store::open_in_memory().unwrap();
    // Unknown -> offline is a transition; repeating it is not.
    assert!(store
        .set_device_status(
            "192.168.1.201",
            4370,
            DeviceStatus::Offline,
            "timeout",
            "admin"
        )
        .unwrap());
    assert!(!store
        .set_device_status(
            "192.168.1.201",
            4370,
            DeviceStatus::Offline,
            "timeout again",
            "admin",
        )
        .unwrap());
    let device = &store.list_devices().unwrap()[0];
    assert_eq!(device.status, DeviceStatus::Offline);
    assert_eq!(device.last_error.as_deref(), Some("timeout again"));

    // A successful sync flips it online, stamps last_sync_at, clears error.
    store
        .record_sync("192.168.1.201", 4370, None, "system")
        .unwrap();
    let device = &store.list_devices().unwrap()[0];
    assert_eq!(device.status, DeviceStatus::Online);
    assert!(device.last_sync_at.is_some());
    assert!(device.last_error.is_none());

    // Failed sync goes offline again; history has 3 transitions.
    store
        .record_sync("192.168.1.201", 4370, Some("connection refused"), "system")
        .unwrap();
    let (history, total) = store
        .device_status_history("192.168.1.201", 4370, 10, 0)
        .unwrap();
    assert_eq!(total, 3);
    assert_eq!(history[0].status, DeviceStatus::Offline);
    assert_eq!(history[0].detail, "connection refused");
    assert_eq!(history[2].status, DeviceStatus::Offline);
}

#[test]
fn migration_v2_database_gains_audit_columns_with_backfill() {
    // Build a current DB with data, then roll it back to the v2 shape
    // (drop every audit column v3 added, drop the refinery history
    // and set user_version = 2, i.e. a pre-refinery v2 database):
    // migration v3 must re-add the columns and backfill from the
    // domain timestamps, with actor 'system' (audit_log keeps its
    // original actor).
    let path = std::env::temp_dir().join(format!("zk-store-v2-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let store = Store::open(&path).unwrap();
        store
            .create_user("admin", "hash", Role::Admin, "admin")
            .unwrap();
        store
            .upsert_device(
                &DeviceUpsert {
                    ip: "192.168.1.201".to_string(),
                    port: 4370,
                    ..Default::default()
                },
                "admin",
            )
            .unwrap();
        store.audit("admin", "probe", "192.168.1.201:4370").unwrap();
    }
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "ALTER TABLE users DROP COLUMN modified_at;
             ALTER TABLE users DROP COLUMN created_by;
             ALTER TABLE users DROP COLUMN modified_by;
             ALTER TABLE sessions DROP COLUMN modified_at;
             ALTER TABLE sessions DROP COLUMN created_by;
             ALTER TABLE sessions DROP COLUMN modified_by;
             ALTER TABLE api_keys DROP COLUMN modified_at;
             ALTER TABLE api_keys DROP COLUMN created_by;
             ALTER TABLE api_keys DROP COLUMN modified_by;
             ALTER TABLE devices DROP COLUMN created_at;
             ALTER TABLE devices DROP COLUMN modified_at;
             ALTER TABLE devices DROP COLUMN created_by;
             ALTER TABLE devices DROP COLUMN modified_by;
             ALTER TABLE employees RENAME COLUMN modified_at TO updated_at;
             ALTER TABLE employees DROP COLUMN created_at;
             ALTER TABLE employees DROP COLUMN created_by;
             ALTER TABLE employees DROP COLUMN modified_by;
             ALTER TABLE attendance_records DROP COLUMN modified_at;
             ALTER TABLE attendance_records DROP COLUMN created_by;
             ALTER TABLE attendance_records DROP COLUMN modified_by;
             ALTER TABLE audit_log DROP COLUMN created_at;
             ALTER TABLE audit_log DROP COLUMN modified_at;
             ALTER TABLE audit_log DROP COLUMN created_by;
             ALTER TABLE audit_log DROP COLUMN modified_by;
             ALTER TABLE device_status_events DROP COLUMN created_at;
             ALTER TABLE device_status_events DROP COLUMN modified_at;
             ALTER TABLE device_status_events DROP COLUMN created_by;
             ALTER TABLE device_status_events DROP COLUMN modified_by;
             DROP TABLE refinery_schema_history;
             PRAGMA user_version = 2;",
        )
        .unwrap();
    }
    {
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), 7);
        let user = store.user_by_username("admin").unwrap().unwrap();
        assert_eq!(user.modified_at, user.created_at);
        assert_eq!(user.created_by, "system");
        assert_eq!(user.modified_by, "system");
        let device = store.list_devices().unwrap().remove(0);
        assert_eq!(device.created_at, device.first_seen);
        assert_eq!(device.modified_at, device.last_seen);
        assert_eq!(device.created_by, "system");
        let (entries, _) = store.list_audit(10, 0).unwrap();
        assert_eq!(entries[0].created_at, entries[0].ts);
        assert_eq!(entries[0].created_by, "admin");
        // Idempotent: reopening does not re-apply.
        drop(store);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), 7);
    }
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(path.with_extension("db-wal"));
    let _ = std::fs::remove_file(path.with_extension("db-shm"));
}

#[test]
fn audit_columns_track_actor_on_insert_and_update() {
    let store = Store::open_in_memory().unwrap();
    let user = store
        .create_user("admin", "hash", Role::Admin, "setup")
        .unwrap();
    assert_eq!(user.created_by, "setup");
    assert_eq!(user.modified_by, "setup");
    assert_eq!(user.created_at, user.modified_at);
    assert!(
        user.created_at.ends_with('Z'),
        "UTC RFC3339: {}",
        user.created_at
    );

    let key = store
        .create_api_key("payroll", "key-hash", Role::Viewer, "admin")
        .unwrap();
    assert_eq!(key.created_by, "admin");
    store.touch_api_key(key.id, "api-key:payroll").unwrap();
    let key = store.api_key_by_id(key.id).unwrap().unwrap();
    assert_eq!(key.modified_by, "api-key:payroll");
    assert!(key.last_used_at.is_some());
    assert!(store.revoke_api_key(key.id, "admin").unwrap());
    let key = store.api_key_by_id(key.id).unwrap().unwrap();
    assert_eq!(key.modified_by, "admin");
    assert_eq!(key.created_by, "admin");

    store
        .upsert_employees(
            "192.168.1.201",
            4370,
            &[("1".to_string(), "An".to_string())],
            "admin",
        )
        .unwrap();
    store
        .upsert_employees(
            "192.168.1.201",
            4370,
            &[("1".to_string(), "An Nguyen".to_string())],
            "system",
        )
        .unwrap();
    let employee = store
        .list_employees("192.168.1.201", 4370)
        .unwrap()
        .remove(0);
    assert_eq!(employee.created_by, "admin");
    assert_eq!(employee.modified_by, "system");

    store
        .insert_attendance(&[record("1", "2026-12-23 08:01:00", 0)], "admin")
        .unwrap();
    let (page, _) = store
        .list_attendance(&AttendanceFilter {
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    // Punch time stays device-local; audit time is UTC.
    assert_eq!(page[0].timestamp, "2026-12-23 08:01:00");
    assert!(page[0].created_at.ends_with('Z'));
    assert_eq!(page[0].created_by, "admin");
}

#[test]
fn reports_overview_employees_monthly_and_search() {
    let store = Store::open_in_memory().unwrap();
    store
        .upsert_device(
            &DeviceUpsert {
                ip: "192.168.1.201".to_string(),
                port: 4370,
                ..Default::default()
            },
            "admin",
        )
        .unwrap();
    store
        .upsert_employees(
            "192.168.1.201",
            4370,
            &[
                ("1".to_string(), "An Nguyen".to_string()),
                ("2".to_string(), "Binh Tran".to_string()),
            ],
            "admin",
        )
        .unwrap();
    store
        .insert_attendance(
            &[
                record("1", "2026-12-01 07:59:00", 0),
                record("1", "2026-12-01 17:30:00", 1),
                record("1", "2026-12-23 08:01:00", 0),
                record("2", "2026-12-23 08:05:00", 0),
                record("2", "2026-11-30 08:05:00", 0),
            ],
            "admin",
        )
        .unwrap();

    let stats = store.overview_stats("2026-12-23", "2026-12").unwrap();
    assert_eq!(stats.devices_total, 1);
    assert_eq!(stats.devices_online, 1);
    assert_eq!(stats.employees_total, 2);
    assert_eq!(stats.punches_today, 2);
    assert_eq!(stats.punches_this_month, 4);

    // Same employee enrolled on a second device still counts once in overview_stats.
    store
        .upsert_employees(
            "192.168.1.202",
            4370,
            &[("1".to_string(), "An Nguyen".to_string())],
            "admin",
        )
        .unwrap();
    assert_eq!(
        store
            .overview_stats("2026-12-23", "2026-12")
            .unwrap()
            .employees_total,
        2
    );

    let (page, total) = store.search_employees(Some("nguyen"), 10, 0).unwrap();
    assert_eq!(total, 2);
    assert_eq!(page[0].user_id_on_device, "1");
    let (_, total) = store
        .search_employees(Some("192.168.1.201"), 10, 0)
        .unwrap();
    assert_eq!(total, 2);
    // LIKE wildcards in the search term are literal, not patterns.
    let (_, total) = store.search_employees(Some("%"), 10, 0).unwrap();
    assert_eq!(total, 0);

    let rows = store
        .monthly_summary("2026-12-01 00:00:00", "2026-12-31 23:59:59", None, None)
        .unwrap();
    assert_eq!(rows.len(), 2);
    let filtered_user = store
        .monthly_summary(
            "2026-12-01 00:00:00",
            "2026-12-31 23:59:59",
            Some("1"),
            None,
        )
        .unwrap();
    assert_eq!(filtered_user.len(), 1);
    assert_eq!(filtered_user[0].user_id_on_device, "1");
    let filtered_search = store
        .monthly_summary(
            "2026-12-01 00:00:00",
            "2026-12-31 23:59:59",
            None,
            Some("binh"),
        )
        .unwrap();
    assert_eq!(filtered_search.len(), 1);
    assert_eq!(filtered_search[0].user_id_on_device, "2");
    let an = rows
        .iter()
        .find(|row| row.user_id_on_device == "1")
        .unwrap();
    assert_eq!(an.user_name.as_deref(), Some("An Nguyen"));
    assert_eq!(an.punch_count, 3);
    assert_eq!(an.days_present, 2);
    assert_eq!(an.first_punch, "2026-12-01 07:59:00");
    assert_eq!(an.last_punch, "2026-12-23 08:01:00");
    assert_eq!(an.days.len(), 2);
    assert_eq!(an.days[0].date, "2026-12-01");
    assert_eq!(an.days[0].first_punch, "2026-12-01 07:59:00");
    assert_eq!(an.days[0].last_punch, "2026-12-01 17:30:00");
    assert_eq!(an.days[0].punch_count, 2);
    assert_eq!(an.days[1].first_punch, an.days[1].last_punch);

    // Attendance search matches employee name and on-device id.
    let (_, total) = store
        .list_attendance(&AttendanceFilter {
            search: Some("binh".to_string()),
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(total, 2);
}

// ---- backup / restore ----

fn temp_db_path(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("zk-store-{tag}-{}.db", std::process::id()))
}

fn remove_db_files(path: &std::path::Path) {
    let _ = std::fs::remove_file(path);
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut sidecar = path.as_os_str().to_owned();
        sidecar.push(suffix);
        let _ = std::fs::remove_file(std::path::PathBuf::from(sidecar));
    }
}

/// Write `bytes` to a temp file, mutate it with raw SQL, read it back.
fn mutated_backup(tag: &str, bytes: &[u8], sql: &str) -> Vec<u8> {
    let path = temp_db_path(tag);
    remove_db_files(&path);
    std::fs::write(&path, bytes).unwrap();
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(sql).unwrap();
    }
    let mutated = std::fs::read(&path).unwrap();
    remove_db_files(&path);
    mutated
}

#[test]
fn backup_restore_roundtrip_replaces_data() {
    let source = Store::open_in_memory().unwrap();
    source
        .create_user("admin", "hash-a", Role::Admin, "admin")
        .unwrap();
    source
        .insert_attendance(&[record("1", "2026-12-23 08:01:00", 0)], "admin")
        .unwrap();
    source.audit("admin", "test_action", "").unwrap();

    let bytes = source.backup_bytes().unwrap();
    assert!(
        bytes.starts_with(b"SQLite format 3\0"),
        "backup must be a standalone SQLite file"
    );

    // Restore into a file-backed store holding different data: the
    // backup replaces it wholesale and survives a reopen (WAL path).
    let path = temp_db_path("roundtrip");
    remove_db_files(&path);
    {
        let target = Store::open(&path).unwrap();
        target
            .create_user("other", "hash-o", Role::Viewer, "admin")
            .unwrap();
        let info = target.restore_bytes(&bytes).unwrap();
        assert_eq!(info.from_version, zk_store::migrations::latest_version());
        assert_eq!(target.user_count().unwrap(), 1);
        assert!(target.user_by_username("admin").unwrap().is_some());
        assert!(target.user_by_username("other").unwrap().is_none());
        let (_, total) = target
            .list_attendance(&AttendanceFilter::default())
            .unwrap();
        assert_eq!(total, 1);
        let (entries, _) = target.list_audit(10, 0).unwrap();
        assert!(entries.iter().any(|entry| entry.action == "test_action"));

        // Mutate, then restore the same bytes again: mutation is gone.
        target
            .create_user("extra", "hash-e", Role::Viewer, "admin")
            .unwrap();
        assert_eq!(target.user_count().unwrap(), 2);
        target.restore_bytes(&bytes).unwrap();
        assert_eq!(target.user_count().unwrap(), 1);
    }
    {
        let reopened = Store::open(&path).unwrap();
        assert_eq!(reopened.user_count().unwrap(), 1);
        assert_eq!(
            reopened.schema_version().unwrap(),
            zk_store::migrations::latest_version()
        );
    }
    remove_db_files(&path);
}

#[test]
fn restore_rejects_invalid_bytes_and_keeps_data() {
    let store = Store::open_in_memory().unwrap();
    store
        .create_user("admin", "hash-a", Role::Admin, "admin")
        .unwrap();

    // A healthy SQLite file that is not a zk-attendance backup.
    let foreign_path = temp_db_path("foreign");
    remove_db_files(&foreign_path);
    {
        let conn = rusqlite::Connection::open(&foreign_path).unwrap();
        conn.execute_batch("CREATE TABLE foo (id INTEGER); PRAGMA user_version = 1;")
            .unwrap();
    }
    let foreign = std::fs::read(&foreign_path).unwrap();
    remove_db_files(&foreign_path);

    let mut magic_then_garbage = b"SQLite format 3\0".to_vec();
    magic_then_garbage.extend_from_slice(&[0u8; 512]);

    for (label, bytes) in [
        ("empty", Vec::new()),
        ("not sqlite", b"this is not a database file at all".to_vec()),
        ("truncated header", b"SQLite format 3".to_vec()),
        ("magic then garbage", magic_then_garbage),
        ("foreign sqlite", foreign),
    ] {
        let err = store.restore_bytes(&bytes).unwrap_err();
        assert!(
            matches!(err, StoreError::Invalid(_)),
            "{label}: expected Invalid, got {err}"
        );
        // Current database untouched.
        assert_eq!(store.user_count().unwrap(), 1, "{label}");
        assert!(
            store.user_by_username("admin").unwrap().is_some(),
            "{label}"
        );
    }
}

#[test]
fn restore_rejects_newer_schema_version() {
    let source = Store::open_in_memory().unwrap();
    source
        .create_user("admin", "hash-a", Role::Admin, "admin")
        .unwrap();
    let bytes = source.backup_bytes().unwrap();
    let newer = mutated_backup(
        "newer",
        &bytes,
        &format!(
            "PRAGMA user_version = {};",
            zk_store::migrations::latest_version() + 1
        ),
    );

    let target = Store::open_in_memory().unwrap();
    target
        .create_user("keeper", "hash-k", Role::Admin, "admin")
        .unwrap();
    let err = target.restore_bytes(&newer).unwrap_err();
    assert!(matches!(err, StoreError::Invalid(_)), "got: {err}");
    assert!(err.to_string().contains("unsupported"), "got: {err}");
    assert_eq!(target.user_count().unwrap(), 1);
    assert!(target.user_by_username("keeper").unwrap().is_some());
}

#[test]
fn restore_upgrades_older_schema() {
    let source = Store::open_in_memory().unwrap();
    source
        .create_user("admin", "hash-a", Role::Admin, "admin")
        .unwrap();
    let bytes = source.backup_bytes().unwrap();
    // Roll the backup back to schema v1 by undoing v2 + v3.
    let v1 = mutated_backup(
        "v1",
        &bytes,
        "DROP TABLE device_status_events;
         ALTER TABLE devices DROP COLUMN status;
         ALTER TABLE devices DROP COLUMN last_sync_at;
         ALTER TABLE devices DROP COLUMN last_error;
         ALTER TABLE users DROP COLUMN modified_at;
         ALTER TABLE users DROP COLUMN created_by;
         ALTER TABLE users DROP COLUMN modified_by;
         ALTER TABLE sessions DROP COLUMN modified_at;
         ALTER TABLE sessions DROP COLUMN created_by;
         ALTER TABLE sessions DROP COLUMN modified_by;
         ALTER TABLE api_keys DROP COLUMN modified_at;
         ALTER TABLE api_keys DROP COLUMN created_by;
         ALTER TABLE api_keys DROP COLUMN modified_by;
         ALTER TABLE devices DROP COLUMN created_at;
         ALTER TABLE devices DROP COLUMN modified_at;
         ALTER TABLE devices DROP COLUMN created_by;
         ALTER TABLE devices DROP COLUMN modified_by;
         ALTER TABLE employees RENAME COLUMN modified_at TO updated_at;
             ALTER TABLE employees DROP COLUMN created_at;
         ALTER TABLE employees DROP COLUMN created_by;
         ALTER TABLE employees DROP COLUMN modified_by;
         ALTER TABLE attendance_records DROP COLUMN modified_at;
         ALTER TABLE attendance_records DROP COLUMN created_by;
         ALTER TABLE attendance_records DROP COLUMN modified_by;
         ALTER TABLE audit_log DROP COLUMN created_at;
         ALTER TABLE audit_log DROP COLUMN modified_at;
         ALTER TABLE audit_log DROP COLUMN created_by;
         ALTER TABLE audit_log DROP COLUMN modified_by;
         DROP TABLE refinery_schema_history;
         PRAGMA user_version = 1;",
    );

    let target = Store::open_in_memory().unwrap();
    let info = target.restore_bytes(&v1).unwrap();
    assert_eq!(info.from_version, 1);
    assert_eq!(
        target.schema_version().unwrap(),
        zk_store::migrations::latest_version(),
        "older backup must be migrated up on restore"
    );
    assert!(target.user_by_username("admin").unwrap().is_some());
    // v2 columns/tables are back and queryable.
    assert!(target.list_devices().unwrap().is_empty());
}

#[test]
fn refinery_history_recorded_and_pre_refinery_v3_baselined() {
    let path = temp_db_path("refinery");
    remove_db_files(&path);
    let history = |path: &std::path::Path| -> Vec<(i64, String, String)> {
        let conn = rusqlite::Connection::open(path).unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT version, name, checksum FROM refinery_schema_history \
                 ORDER BY version",
            )
            .unwrap();
        stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
    };
    {
        let store = Store::open(&path).unwrap();
        store
            .create_user("admin", "hash", Role::Admin, "admin")
            .unwrap();
        assert_eq!(store.schema_version().unwrap(), 7);
    }
    let rows = history(&path);
    assert_eq!(
        rows.iter().map(|row| row.0).collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5, 6, 7]
    );
    assert_eq!(rows[2].1, "audit_columns");
    assert_eq!(rows[3].1, "pad_user_ids");
    assert_eq!(rows[4].1, "attendance_user_indexes");
    assert_eq!(rows[5].1, "attendance_sort_index");
    assert_eq!(rows[6].1, "attendance_daily_covering_index");
    assert!(rows.iter().all(|row| !row.2.is_empty()));
    // Simulate a pre-refinery v3 database (legacy marker only):
    // reopening must baseline the history without re-running SQL
    // or losing data.
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("DROP TABLE refinery_schema_history; PRAGMA user_version = 3;")
            .unwrap();
    }
    {
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), 7);
        assert_eq!(store.user_count().unwrap(), 1);
        assert!(store.user_by_username("admin").unwrap().is_some());
    }
    assert_eq!(history(&path), rows, "baseline must restore exact history");
    remove_db_files(&path);
}

#[test]
fn refinery_checksum_tamper_is_rejected() {
    let path = temp_db_path("tamper");
    remove_db_files(&path);
    {
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), 7);
    }
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute(
            "UPDATE refinery_schema_history SET checksum = '1' WHERE version = 3",
            [],
        )
        .unwrap();
    }
    let err = Store::open(&path).unwrap_err();
    assert!(
        err.to_string().contains("migration"),
        "tampered checksum must fail migration verification: {err}"
    );
    remove_db_files(&path);
}

#[test]
fn migration_v4_pads_user_ids_and_dedupes() {
    let path = temp_db_path("pad-v4");
    remove_db_files(&path);
    {
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), 7);
    }
    // Roll back to a v3-shaped database holding both code forms:
    // drop refinery history, mark legacy version 3, insert raw rows.
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "DROP TABLE refinery_schema_history;
             PRAGMA user_version = 3;
             INSERT INTO devices (ip, port, name, first_seen, last_seen,
                                  created_at, created_by, modified_at, modified_by)
               VALUES ('172.16.18.11', 4370, '', '2026-12-17T00:00:00Z',
                       '2026-12-17T00:00:00Z', '2026-12-17T00:00:00Z', 'system',
                       '2026-12-17T00:00:00Z', 'system');
             INSERT INTO employees (device_ip, device_port, user_id_on_device, name, privilege,
                                    created_at, created_by, modified_at, modified_by) VALUES
               ('172.16.18.11', 4370, '123456', '', 0,
                '2026-12-17T00:00:00Z', 'system', '2026-12-17T00:00:00Z', 'system'),
               ('172.16.18.11', 4370, '00123456', 'Scott', 0,
                '2026-12-17T00:00:00Z', 'system', '2026-12-17T01:00:00Z', 'system'),
               ('172.16.18.11', 4370, '734', 'Anomaly', 0,
                '2026-12-17T00:00:00Z', 'system', '2026-12-17T00:00:00Z', 'system'),
               ('172.16.18.11', 4370, 'NV12', 'Alphanumeric', 0,
                '2026-12-17T00:00:00Z', 'system', '2026-12-17T00:00:00Z', 'system');
             INSERT INTO attendance_records
               (device_ip, device_port, user_id_on_device, timestamp, status, punch, source,
                created_at, created_by, modified_at, modified_by) VALUES
               ('172.16.18.11', 4370, '123456', '2026-12-17 13:04:14', 4, 0, 'history',
                '2026-12-17T06:00:00Z', 'system', '2026-12-17T06:00:00Z', 'system'),
               ('172.16.18.11', 4370, '00123456', '2026-12-17 13:04:14', 4, 0, 'history',
                '2026-12-17T07:00:00Z', 'system', '2026-12-17T07:00:00Z', 'system'),
               ('172.16.18.11', 4370, '310', '2026-12-17 13:31:26', 4, 0, 'history',
                '2026-12-17T06:00:00Z', 'system', '2026-12-17T06:00:00Z', 'system'),
               ('172.16.18.11', 4370, '1234567', '2026-12-17 13:40:00', 4, 0, 'history',
                '2026-12-17T06:00:00Z', 'system', '2026-12-17T06:00:00Z', 'system');",
        )
        .unwrap();
    }
    let store = Store::open(&path).unwrap();
    assert_eq!(store.schema_version().unwrap(), 7);
    let (employees, total) = store.search_employees(None, 10, 0).unwrap();
    assert_eq!(
        total, 3,
        "123456/00123456 must merge, 734 anomaly + NV12 untouched"
    );
    let scott = employees
        .iter()
        .find(|e| e.user_id_on_device == "00123456")
        .unwrap();
    assert_eq!(scott.name, "Scott");
    assert!(employees.iter().any(|e| e.user_id_on_device == "734"));
    let (records, total) = store
        .list_attendance(&AttendanceFilter {
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(total, 3, "duplicate punch must dedupe");
    assert!(records.iter().any(|r| r.user_id_on_device == "00123456"));
    assert!(records.iter().any(|r| r.user_id_on_device == "01234567"));
    assert!(records.iter().any(|r| r.user_id_on_device == "310"));
    remove_db_files(&path);
}

#[test]
fn monthly_merges_devices_and_reports_daily_first_last() {
    let store = Store::open_in_memory().unwrap();
    let mut other_device = record("00000734", "2026-12-17 17:45:00", 1);
    other_device.device_ip = "172.16.18.12".to_string();
    store
        .insert_attendance(
            &[
                record("00000734", "2026-12-17 07:58:00", 0),
                record("00000734", "2026-12-17 12:01:00", 1),
                other_device,
                record("00000734", "2026-12-18 08:02:00", 0),
                record("00000999", "2026-12-17 09:00:00", 0),
            ],
            "admin",
        )
        .unwrap();
    store
        .upsert_employees(
            "172.16.18.12",
            4370,
            &[("00000734".to_string(), "Scott".to_string())],
            "admin",
        )
        .unwrap();
    let rows = store
        .monthly_summary("2026-12-01 00:00:00", "2026-12-31 23:59:59", None, None)
        .unwrap();
    assert_eq!(rows.len(), 2);
    let scott = rows
        .iter()
        .find(|row| row.user_id_on_device == "00000734")
        .unwrap();
    assert_eq!(scott.user_name.as_deref(), Some("Scott"));
    assert_eq!(scott.days_present, 2);
    assert_eq!(scott.punch_count, 4);
    assert_eq!(scott.days[0].date, "2026-12-17");
    assert_eq!(scott.days[0].first_punch, "2026-12-17 07:58:00");
    assert_eq!(scott.days[0].last_punch, "2026-12-17 17:45:00");
    assert_eq!(scott.days[0].punch_count, 3);
    assert_eq!(scott.days[1].first_punch, scott.days[1].last_punch);
    let unknown = rows
        .iter()
        .find(|row| row.user_id_on_device == "00000999")
        .unwrap();
    assert_eq!(unknown.user_name, None);

    // list_attendance falls back to another device's employee name and matches name search.
    let (scott_records, scott_total) = store
        .list_attendance(&AttendanceFilter {
            search: Some("scott".to_string()),
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(scott_total, 4);
    assert!(scott_records
        .iter()
        .all(|r| r.user_name.as_deref() == Some("Scott")));
}
