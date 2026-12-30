//! End-to-end restore-flow integration test across the db, backup and
//! settings crates: create a real SQLite database, write a backup archive,
//! read and validate it, and apply its settings to an existing user store
//! without data loss.

use std::collections::HashSet;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

use metrolist_backup::manifest::{
    BackupManifest, BackupPlatform, PortableSetting, PortableSettings, SettingType,
};
use metrolist_backup::{
    apply_portable_settings, read_backup_archive, write_backup_archive, BackupArchiveInput,
};
use metrolist_db::{validate_database_file, CURRENT_DATABASE_VERSION};
use metrolist_settings::{secret_settings_keys, AppPaths, BaseDirs, SettingsStore};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_root(test: &str) -> std::path::PathBuf {
    let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!(
        "metrolist-restoreflow-{}-{test}-{unique}",
        std::process::id()
    ))
}

fn app_paths(root: &std::path::Path) -> AppPaths {
    AppPaths::from_base(&BaseDirs {
        config_home: root.join("config"),
        state_home: root.join("state"),
        data_home: root.join("data"),
        cache_home: root.join("cache"),
    })
}

/// Creates a small but real SQLite database at `path` with the current
/// schema version and a Room identity hash.
fn create_database(path: &std::path::Path) -> Vec<u8> {
    let conn = rusqlite::Connection::open(path).expect("create db");
    conn.execute_batch(&format!(
        "PRAGMA user_version = {CURRENT_DATABASE_VERSION};
         CREATE TABLE room_master_table (identity_hash TEXT NOT NULL);
         INSERT INTO room_master_table (identity_hash) VALUES ('test-identity-hash');
         CREATE TABLE song (id TEXT PRIMARY KEY, title TEXT NOT NULL);
         CREATE TABLE artist (id TEXT PRIMARY KEY, name TEXT NOT NULL);
         INSERT INTO song (id, title) VALUES ('abc', 'Song ÄÜÖ');
         INSERT INTO artist (id, name) VALUES ('a1', 'Artist');"
    ))
    .expect("schema");
    drop(conn);
    fs::read(path).expect("read db bytes")
}

#[test]
fn full_backup_restore_flow_without_data_loss() {
    let root = temp_root("full");
    let paths = app_paths(&root);
    fs::create_dir_all(paths.settings_file.parent().unwrap()).unwrap();
    fs::create_dir_all(&root).unwrap();

    // 1. Real database with current schema version.
    let db_path = root.join("metrolist.db");
    let db_bytes = create_database(&db_path);

    // 2. Existing user settings (authored fixture).
    fs::write(
        &paths.settings_file,
        "themeMode=LIGHT\nlegacyKey=survives\nremoveMe=gone\n",
    )
    .unwrap();

    // 3. Write a backup archive.
    let manifest = BackupManifest {
        format_version: 2,
        platform: BackupPlatform::Desktop,
        database_version: Some(CURRENT_DATABASE_VERSION),
    };
    let settings = PortableSettings {
        format_version: 1,
        entries: vec![
            PortableSetting {
                key: "themeMode".to_string(),
                setting_type: SettingType::String,
                value: "DARK".to_string(),
            },
            PortableSetting {
                key: "pureBlack".to_string(),
                setting_type: SettingType::Boolean,
                value: "true".to_string(),
            },
            PortableSetting {
                key: "innerTubeCookie".to_string(),
                setting_type: SettingType::String,
                value: "secret-cookie".to_string(),
            },
        ],
    };
    let zip_bytes = write_backup_archive(&BackupArchiveInput {
        manifest: &manifest,
        settings: Some(&settings),
        database: &db_bytes,
    })
    .expect("write backup");

    // 4. Read and validate the archive.
    let archive = read_backup_archive(&zip_bytes).expect("read backup");
    assert_eq!(
        archive.manifest.database_version,
        Some(CURRENT_DATABASE_VERSION)
    );
    assert_eq!(archive.database, db_bytes);

    // 5. Validate the database from the archive (written to a temp file).
    let restored_db_path = root.join("restored.db");
    fs::write(&restored_db_path, &archive.database).expect("write restored db");
    let validation = validate_database_file(&restored_db_path).expect("validate db");
    assert!(validation.is_valid(), "{validation:?}");
    let info = metrolist_db::read_database_info(
        &rusqlite::Connection::open_with_flags(
            &restored_db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .expect("open restored"),
    )
    .expect("read info");
    assert_eq!(info.user_version, CURRENT_DATABASE_VERSION);
    assert_eq!(
        info.room_identity_hash.as_deref(),
        Some("test-identity-hash")
    );

    // 6. Apply the backup settings to the existing user store.
    let mut store = SettingsStore::load(&paths, HashSet::new()).expect("load store");
    let backup_settings = archive.settings.expect("settings in archive");
    let removed: HashSet<String> = ["removeMe".to_string()].into_iter().collect();
    let result = apply_portable_settings(
        &mut store,
        &backup_settings,
        &removed,
        secret_settings_keys(),
    )
    .expect("apply settings");
    assert_eq!(result.applied, 2);
    assert_eq!(result.secret_entries.len(), 1);
    assert_eq!(result.secret_entries[0].key, "innerTubeCookie");
    store.save(&paths).expect("save store");

    // 7. Reload and assert: no data loss, secrets partitioned out.
    let reloaded = SettingsStore::load(&paths, HashSet::new()).expect("reload");
    assert_eq!(reloaded.get_string("themeMode"), Some("DARK"));
    assert_eq!(reloaded.get_bool("pureBlack"), Some(true));
    assert_eq!(reloaded.get_string("legacyKey"), Some("survives"));
    assert_eq!(reloaded.get_string("removeMe"), None);
    assert_eq!(reloaded.get_string("innerTubeCookie"), None);
    let raw = fs::read_to_string(&paths.settings_file).expect("read properties");
    assert!(!raw.contains("secret-cookie"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn backup_with_future_database_version_is_rejected() {
    let root = temp_root("future");
    fs::create_dir_all(&root).unwrap();
    let db_path = root.join("metrolist.db");
    let db_bytes = create_database(&db_path);
    let manifest = BackupManifest {
        format_version: 2,
        platform: BackupPlatform::Desktop,
        database_version: Some(CURRENT_DATABASE_VERSION + 1),
    };
    let result = write_backup_archive(&BackupArchiveInput {
        manifest: &manifest,
        settings: None,
        database: &db_bytes,
    });
    assert!(result.is_err(), "future db version must be rejected");
    let _ = fs::remove_dir_all(&root);
}
