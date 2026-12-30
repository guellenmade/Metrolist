//! Legacy restore-flow integration test: a version-1 database (the
//! original's `android-v1.sql` fixture) is converted into a current-schema
//! database via `copy_legacy_tables` + `apply_legacy_data_migrations` and
//! then passes the restore validation.

use std::path::Path;

use metrolist_backup::legacy_convert::{
    apply_legacy_data_migrations, copy_legacy_tables, legacy_data_migrations,
};
use metrolist_backup::validate_restored_database;
use metrolist_db::load_schema;

fn schemas_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../shared/schemas/com.metrolist.shared.db.MusicDatabase")
}

fn fixture_sql() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../desktopApp/src/jvmTest/resources/backup/android-v1.sql");
    std::fs::read_to_string(path).expect("read android-v1.sql fixture")
}

fn current_shaped_db() -> rusqlite::Connection {
    let schema = load_schema(&schemas_dir(), 73).expect("load 73.json");
    let conn = rusqlite::Connection::open_in_memory().expect("db");
    for entity in &schema.entities {
        let sql = entity
            .create_sql
            .replace("${TABLE_NAME}", &entity.table_name);
        conn.execute_batch(&sql)
            .unwrap_or_else(|e| panic!("create {} failed: {e}", entity.table_name));
    }
    conn.execute_batch("PRAGMA user_version = 73")
        .expect("version");
    conn
}

#[test]
fn legacy_v1_fixture_converts_into_current_schema_and_validates() {
    // Source: the original's legacy Android v1 fixture.
    let source = rusqlite::Connection::open_in_memory().expect("source");
    source.execute_batch(&fixture_sql()).expect("fixture sql");
    let source_version: u32 = source
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .expect("version");
    assert_eq!(source_version, 1);

    // Sanity: the fixture actually contains rows to copy.
    let fixture_songs: i64 = source
        .query_row("SELECT COUNT(*) FROM song", [], |r| r.get(0))
        .expect("count");
    assert!(fixture_songs > 0, "fixture must contain songs");

    // Target: current (v73) schema shape.
    let target = current_shaped_db();

    // Convert.
    let copied = copy_legacy_tables(&source, &target, 1).expect("copy legacy tables");
    assert!(copied > 0, "expected rows to be copied, got {copied}");

    // Legacy data migrations for version 1 exist and apply cleanly.
    let statements = legacy_data_migrations(1).expect("migrations for v1");
    assert!(
        !statements.is_empty(),
        "v1 must have legacy data migrations"
    );
    let applied = apply_legacy_data_migrations(&target, 1).expect("apply legacy migrations");
    assert_eq!(applied, statements.len());

    // The converted database validates as restorable. Rebuild the same
    // conversion on a file-backed database so it can be validated from disk.
    let path =
        std::env::temp_dir().join(format!("metrolist-legacy-flow-{}.db", std::process::id()));
    let bytes = {
        let file_conn = rusqlite::Connection::open(&path).expect("file db");
        let schema = load_schema(&schemas_dir(), 73).expect("load 73.json");
        for entity in &schema.entities {
            let sql = entity
                .create_sql
                .replace("${TABLE_NAME}", &entity.table_name);
            file_conn.execute_batch(&sql).expect("create");
        }
        file_conn
            .execute_batch("PRAGMA user_version = 73")
            .expect("version");
        let copied2 = copy_legacy_tables(&source, &file_conn, 1).expect("copy to file");
        assert_eq!(copied2, copied);
        apply_legacy_data_migrations(&file_conn, 1).expect("apply to file");
        drop(file_conn);
        let bytes = std::fs::read(&path).expect("read db file");
        let _ = std::fs::remove_file(&path);
        bytes
    };

    let report = validate_restored_database(&bytes).expect("validate converted db");
    assert!(
        report.is_acceptable(),
        "converted legacy db must be restorable: {report:?}"
    );
    assert_eq!(report.user_version, 73);
}

#[test]
fn legacy_data_migrations_are_empty_for_recent_versions() {
    // From version 51 on the original has no legacy data migrations.
    assert!(legacy_data_migrations(51).expect("v51").is_empty());
    assert!(legacy_data_migrations(73).expect("v73").is_empty());
    // Unsupported versions are errors, like the original throws.
    assert!(legacy_data_migrations(999).is_err());
}
