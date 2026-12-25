//! PostgreSQL integration tests, gated on `ZK_TEST_DATABASE_URL`.
//!
//! Without the variable every test skips cleanly (local dev has no
//! PostgreSQL); CI provides a postgres service container and sets it.
//! Each test creates its own throwaway database on that server and
//! drops it afterwards, so tests are isolated and rerunnable. The
//! account in the URL therefore needs CREATEDB (the CI superuser
//! has it). Use a plain `sslmode=disable` URL for tests.

use zk_store::{
    AttendanceFilter, AttendanceInsert, BackendKind, DeviceStatus, DeviceUpsert, Role, Store,
    StoreError,
};

/// Create a fresh database for one test; returns (admin_url, test_url,
/// db_name) or `None` when the env gate is unset.
fn fresh_database(tag: &str) -> Option<(String, String, String)> {
    let admin_url = std::env::var("ZK_TEST_DATABASE_URL").ok()?;
    let db_name = format!(
        "zk_test_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos() % 1_000_000_000)
            .unwrap_or(0)
    );
    let mut admin = postgres::Client::connect(&admin_url, postgres::NoTls)
        .expect("ZK_TEST_DATABASE_URL must connect");
    admin
        .batch_execute(&format!("CREATE DATABASE \"{db_name}\""))
        .expect("create test database");
    // Swap the database name in the URL path, keeping any query.
    let (base, query) = match admin_url.split_once('?') {
        Some((base, query)) => (base, Some(query)),
        None => (admin_url.as_str(), None),
    };
    let (authority, _) = base.rsplit_once('/').expect("url has a database path");
    let mut test_url = format!("{authority}/{db_name}");
    if let Some(query) = query {
        test_url.push('?');
        test_url.push_str(query);
    }
    Some((admin_url, test_url, db_name))
}

fn drop_database(admin_url: &str, db_name: &str) {
    if let Ok(mut admin) = postgres::Client::connect(admin_url, postgres::NoTls) {
        let _ = admin.batch_execute(&format!(
            "DROP DATABASE IF EXISTS \"{db_name}\" WITH (FORCE)"
        ));
    }
}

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
fn postgres_migrations_idempotent_and_user_crud() {
    let Some((admin_url, url, db_name)) = fresh_database("users") else {
        eprintln!("skipping: ZK_TEST_DATABASE_URL not set");
        return;
    };
    let result = std::panic::catch_unwind(|| {
        let store = Store::open_postgres(&url).unwrap();
        assert_eq!(store.backend_kind(), BackendKind::Postgres);
        assert_eq!(
            store.schema_version().unwrap(),
            zk_store::migrations::latest_version()
        );
        assert!(!store.describe().contains('@'), "describe leaks userinfo");
        // Reopening must not re-apply migrations or fail.
        let store = Store::open_postgres(&url).unwrap();
        assert_eq!(store.user_count().unwrap(), 0);

        let admin = store
            .create_user("admin", "hash-a", Role::Admin, "admin")
            .unwrap();
        assert!(admin.id > 0);
        // Audit columns (migration v3): actor + UTC timestamps.
        assert_eq!(admin.created_by, "admin");
        assert_eq!(admin.modified_by, "admin");
        assert!(admin.created_at.ends_with('Z'));
        let err = store
            .create_user("admin", "hash-x", Role::Viewer, "admin")
            .unwrap_err();
        assert!(matches!(err, StoreError::Conflict(_)), "got: {err}");

        store
            .create_session("token-hash", admin.id, "2999-01-01T00:00:00Z", "admin")
            .unwrap();
        let (session, user) = store.session_user("token-hash").unwrap().unwrap();
        assert_eq!(session.user_id, admin.id);
        assert_eq!(user.username, "admin");
        assert!(store.delete_session("token-hash").unwrap());

        let key = store
            .create_api_key("ci", "key-hash", Role::Viewer, "admin")
            .unwrap();
        assert_eq!(
            store.api_key_by_hash("key-hash").unwrap().unwrap().id,
            key.id
        );
        store.touch_api_key(key.id, "api-key:ci").unwrap();
        assert_eq!(
            store.api_key_by_id(key.id).unwrap().unwrap().modified_by,
            "api-key:ci"
        );
        assert!(store.revoke_api_key(key.id, "admin").unwrap());
        assert!(store.api_key_by_hash("key-hash").unwrap().is_none());

        // Pre-refinery baseline: drop the history table (legacy
        // zk_schema_migrations marker stays at v3) and reopen; the
        // history must be reseeded without re-running SQL or
        // losing the admin account.
        {
            let mut raw = postgres::Client::connect(&url, postgres::NoTls).unwrap();
            raw.batch_execute("DROP TABLE refinery_schema_history")
                .unwrap();
        }
        let store = Store::open_postgres(&url).unwrap();
        assert_eq!(
            store.schema_version().unwrap(),
            zk_store::migrations::latest_version()
        );
        assert!(store.user_by_username("admin").unwrap().is_some());
        {
            let mut raw = postgres::Client::connect(&url, postgres::NoTls).unwrap();
            let count: i64 = raw
                .query_one("SELECT COUNT(*) FROM refinery_schema_history", &[])
                .unwrap()
                .get(0);
            assert_eq!(count, zk_store::migrations::latest_version());
        }

        // Backup/restore are SQLite-only, with a typed error.
        assert!(matches!(
            store.backup_bytes(),
            Err(StoreError::Unsupported(_))
        ));
        assert!(matches!(
            store.restore_bytes(b"whatever"),
            Err(StoreError::Unsupported(_))
        ));
    });
    drop_database(&admin_url, &db_name);
    result.unwrap();
}

#[test]
fn postgres_devices_attendance_reports_audit() {
    let Some((admin_url, url, db_name)) = fresh_database("data") else {
        eprintln!("skipping: ZK_TEST_DATABASE_URL not set");
        return;
    };
    let result = std::panic::catch_unwind(|| {
        let store = Store::open_postgres(&url).unwrap();
        store
            .upsert_device(
                &DeviceUpsert {
                    ip: "192.168.1.201".to_string(),
                    port: 4370,
                    name: Some("Gate".to_string()),
                    users_count: Some(2),
                    ..Default::default()
                },
                "admin",
            )
            .unwrap();
        let devices = store.list_devices().unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].status, DeviceStatus::Online);
        // Transition-only history: online (upsert), offline, offline again.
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
                "timeout",
                "admin"
            )
            .unwrap());
        let (history, total) = store
            .device_status_history("192.168.1.201", 4370, 10, 0)
            .unwrap();
        assert_eq!(total, 2);
        assert_eq!(history[0].status, DeviceStatus::Offline);
        store
            .record_sync("192.168.1.201", 4370, None, "system")
            .unwrap();
        assert_eq!(
            store.list_devices().unwrap()[0].status,
            DeviceStatus::Online
        );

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
        let (found, total) = store.search_employees(Some("an"), 10, 0).unwrap();
        assert_eq!(total, 2, "ILIKE substring search: {found:?}");

        let records = vec![
            record("1", "2026-12-23 08:00:00", 0),
            record("1", "2026-12-23 17:00:00", 1),
            record("2", "2026-12-23 08:05:00", 0),
        ];
        assert_eq!(store.insert_attendance(&records, "admin").unwrap(), 3);
        // Dedup: re-inserting the same batch inserts nothing.
        assert_eq!(store.insert_attendance(&records, "admin").unwrap(), 0);
        assert_eq!(store.attendance_count().unwrap(), 3);

        let (page, total) = store
            .list_attendance(&AttendanceFilter {
                search: Some("an nguyen".to_string()),
                limit: 10,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(total, 2);
        assert_eq!(page[0].user_name.as_deref(), Some("An Nguyen"));

        let stats = store.overview_stats("2026-12-23", "2026-12").unwrap();
        assert_eq!(stats.devices_total, 1);
        assert_eq!(stats.employees_total, 2);
        assert_eq!(stats.punches_today, 3);
        assert_eq!(stats.punches_this_month, 3);

        let monthly = store
            .monthly_summary("2026-12-01 00:00:00", "2026-12-31 23:59:59", None, None)
            .unwrap();
        assert_eq!(monthly.len(), 2);
        let an = monthly
            .iter()
            .find(|row| row.user_id_on_device == "1")
            .unwrap();
        assert_eq!(an.punch_count, 2);
        assert_eq!(an.days_present, 1);
        assert_eq!(an.first_punch, "2026-12-23 08:00:00");

        store.audit("admin", "test_action", "detail").unwrap();
        let (entries, total) = store.list_audit(10, 0).unwrap();
        assert_eq!(total, 1);
        assert_eq!(entries[0].action, "test_action");
    });
    drop_database(&admin_url, &db_name);
    result.unwrap();
}
