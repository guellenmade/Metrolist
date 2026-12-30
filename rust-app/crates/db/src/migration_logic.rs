//! Kotlin-side migration logic of the original, ported to Rust.
//!
//! Ported from the GPL-3.0 Kotlin original
//! `shared/src/commonMain/kotlin/com/metrolist/shared/db/DatabaseMigrations.kt`:
//! * `normalizeLegacySpeedDial` (used by `MIGRATION_36_37` and `MIGRATION_38_39`),
//! * the `tableColumns` guards of `MIGRATION_38_39` and `MIGRATION_46_47`,
//! * the deliberate no-op `MIGRATION_37_38`.
//!
//! These are exactly the four steps flagged `has_kotlin_logic = true` in
//! [`crate::migrations_data`]. This module contains only that logic; the fixed
//! SQL of all other steps stays in `migrations_data.rs` and is executed by the
//! runner (`migrate.rs`).
//!
//! # Runner contract (who executes which SQL)
//!
//! * Steps with `has_kotlin_logic = false`: the runner executes
//!   `MigrationStep::sql_statements` as before and does not call this module
//!   ([`apply_kotlin_logic`] returns `Ok(false)` for them).
//! * Steps with `has_kotlin_logic = true` (36->37, 37->38, 38->39, 46->47):
//!   the runner must call [`apply_kotlin_logic`] **instead of** executing the
//!   step's `sql_statements`:
//!   * 36->37 and 37->38 have no `sql_statements`; [`apply_kotlin_logic`] does
//!     everything (normalize / no-op).
//!   * 38->39: the three `ALTER TABLE speed_dial ADD COLUMN ...` statements
//!     stored in `migrations_data.rs` are executed **here**, each only when the
//!     column is missing (Kotlin `tableColumns` guard). The SQL text is
//!     generated exactly like the Kotlin original generates it; the unit test
//!     `generated_38_39_sql_matches_migrations_data` asserts it is
//!     byte-identical to `migrations_data.rs`. A runner that additionally
//!     executed `sql_statements` would fail with "duplicate column name".
//!   * 46->47: the `ALTER TABLE speed_dial ADD COLUMN musicVideoType TEXT`
//!     statement is taken from `migrations_data.rs` and executed **here** only
//!     when the column is missing (Kotlin `tableColumns` guard).
//! * [`apply_kotlin_logic`] never touches `PRAGMA user_version`; the runner
//!   sets the target version after the step succeeded, in the same transaction.
//! * Return value: `Ok(true)` = step handled (logic ran; guards may have made
//!   it a no-op), `Ok(false)` = unknown step (not one of the four flagged
//!   steps), `Err` = SQL failure (the runner should roll back the step
//!   transaction exactly like for a failing `sql_statements` entry).
//!
//! # Deliberate deviations from the Kotlin original
//!
//! The Kotlin original guards only on *column* existence (`PRAGMA table_info`);
//! on a database without a `speed_dial` table it would attempt the `ALTER TABLE`
//! statements and fail with "no such table: speed_dial". This port additionally
//! guards every `ALTER TABLE` on the *table* existing (sqlite_master) and skips
//! silently otherwise. On real databases this changes nothing (`speed_dial` is
//! a Room entity of every schema version >= 36, see
//! `shared/schemas/com.metrolist.shared.db.MusicDatabase/36.json`); it only
//! turns a crash into a no-op for hand-crafted or corrupt databases.

use std::collections::HashSet;

use rusqlite::{params, Connection};

use crate::migrations_data::migration;

/// Columns `MIGRATION_38_39` adds to `speed_dial` when missing, in the
/// original's order ("Legacy imports can already contain these columns at
/// version 38").
const MIGRATION_38_39_COLUMNS: [&str; 3] = ["subtitleIds", "albumId", "albumName"];

/// Executes the Kotlin-side logic of the migration step
/// `from_version -> to_version` on `conn`.
///
/// Handles exactly the four steps flagged `has_kotlin_logic` in
/// [`crate::migrations_data`]: 36->37 and 38->39 (`normalizeLegacySpeedDial`,
/// for 38->39 plus the guarded column ALTERs), 37->38 (deliberate no-op) and
/// 46->47 (`tableColumns` guard around the step SQL). See the module docs for
/// the runner contract and the deliberate deviations from the original.
///
/// Returns `Ok(true)` when the step was handled, `Ok(false)` for any other
/// step, and `Err` when a SQL statement failed.
pub fn apply_kotlin_logic(
    conn: &Connection,
    from_version: u32,
    to_version: u32,
) -> Result<bool, rusqlite::Error> {
    match (from_version, to_version) {
        (36, 37) => {
            // MIGRATION_36_37: `migrate() = normalizeLegacySpeedDial(connection)`.
            normalize_legacy_speed_dial(conn)?;
            Ok(true)
        }
        // MIGRATION_37_38: deliberate no-op in the original (`migrate() = Unit`).
        (37, 38) => Ok(true),
        (38, 39) => {
            migrate_38_39(conn)?;
            Ok(true)
        }
        (46, 47) => {
            migrate_46_47(conn)?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// `true` when `table` exists in the main schema. Port of the Kotlin
/// `tableExists` helper (`SELECT name FROM sqlite_master WHERE type = 'table'
/// AND name = ...`, first `step()`).
fn table_exists(conn: &Connection, table: &str) -> Result<bool, rusqlite::Error> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        params![table],
        |row| row.get(0),
    )
}

/// Column names of `table` in `PRAGMA table_info` order; empty when the table
/// does not exist. Port of the Kotlin `tableColumns` helper (which reads
/// column index 1 of `PRAGMA table_info($table)`); uses the table-valued
/// pragma function so the table name stays a bound parameter.
fn table_columns(conn: &Connection, table: &str) -> Result<Vec<String>, rusqlite::Error> {
    let mut statement = conn.prepare("SELECT name FROM pragma_table_info(?1)")?;
    let columns = statement.query_map(params![table], |row| row.get::<_, String>(0))?;
    columns.collect()
}

/// Port of `normalizeLegacySpeedDial`: when the legacy table `speed_dial_item`
/// exists, it is merged into `speed_dial` (INSERT OR IGNORE over the shared
/// columns plus DROP TABLE when both tables exist, or ALTER TABLE RENAME TO
/// otherwise). Afterwards the column `index` INTEGER NOT NULL DEFAULT 0 is
/// added when missing.
fn normalize_legacy_speed_dial(conn: &Connection) -> Result<(), rusqlite::Error> {
    if table_exists(conn, "speed_dial_item")? {
        if table_exists(conn, "speed_dial")? {
            // Some upgraded databases have both tables; keep current pins and
            // add legacy ones that are missing.
            let legacy_columns = table_columns(conn, "speed_dial_item")?;
            let current_columns: HashSet<String> =
                table_columns(conn, "speed_dial")?.into_iter().collect();
            // Kotlin: (tableColumns(speed_dial_item) intersect
            // tableColumns(speed_dial)).joinToString { "`$it`" } - the
            // intersection preserves the iteration order of the first set and
            // the default separator is ", ".
            let shared = legacy_columns
                .iter()
                .filter(|column| current_columns.contains(*column))
                .map(|column| format!("`{column}`"))
                .collect::<Vec<_>>()
                .join(", ");
            // Like the original, an empty intersection yields invalid SQL and
            // fails here (in practice both tables always share at least `id`).
            conn.execute_batch(&format!(
                "INSERT OR IGNORE INTO speed_dial ({shared}) SELECT {shared} FROM speed_dial_item"
            ))?;
            conn.execute_batch("DROP TABLE speed_dial_item")?;
        } else {
            conn.execute_batch("ALTER TABLE speed_dial_item RENAME TO speed_dial")?;
        }
    }
    // Deviation from the literal original (see module docs): the ADD COLUMN is
    // additionally guarded on the table existing; Kotlin would fail with
    // "no such table: speed_dial" on a database without any speed dial table.
    if table_exists(conn, "speed_dial")?
        && !table_columns(conn, "speed_dial")?
            .iter()
            .any(|column| column == "index")
    {
        conn.execute_batch("ALTER TABLE speed_dial ADD COLUMN `index` INTEGER NOT NULL DEFAULT 0")?;
    }
    Ok(())
}

/// Port of `MIGRATION_38_39.migrate`: `normalizeLegacySpeedDial` runs first,
/// then each of the three ALTER TABLE statements only when the column is
/// missing from `PRAGMA table_info(`speed_dial`)` (Kotlin snapshots the column
/// set once before the loop).
fn migrate_38_39(conn: &Connection) -> Result<(), rusqlite::Error> {
    normalize_legacy_speed_dial(conn)?;
    // Deviation (see module docs): skip when the table does not exist instead
    // of failing with "no such table: speed_dial".
    if !table_exists(conn, "speed_dial")? {
        return Ok(());
    }
    let columns = table_columns(conn, "speed_dial")?;
    for column in MIGRATION_38_39_COLUMNS {
        if !columns.iter().any(|existing| existing == column) {
            // Byte-identical to the statements stored in `migrations_data.rs`
            // (see the module docs: the runner must not execute that copy).
            conn.execute_batch(&format!(
                "ALTER TABLE speed_dial ADD COLUMN `{column}` TEXT"
            ))?;
        }
    }
    Ok(())
}

/// Port of `MIGRATION_46_47.migrate`: when `musicVideoType` already exists in
/// `PRAGMA table_info(`speed_dial`)`, return without running the SQL ("Some
/// version-46 databases in the field already have this column"); otherwise run
/// the step's SQL statements from [`crate::migrations_data`].
fn migrate_46_47(conn: &Connection) -> Result<(), rusqlite::Error> {
    if table_columns(conn, "speed_dial")?
        .iter()
        .any(|column| column == "musicVideoType")
    {
        return Ok(());
    }
    // Deviation (see module docs): skip when the table does not exist instead
    // of failing with "no such table: speed_dial".
    if !table_exists(conn, "speed_dial")? {
        return Ok(());
    }
    let step = migration(46, 47).expect("step 46 -> 47 is registered in migrations_data");
    for statement in step.sql_statements {
        conn.execute_batch(statement)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migrations_data::MIGRATIONS;

    fn mem_db() -> Connection {
        Connection::open_in_memory().expect("open in-memory db")
    }

    fn table_names(conn: &Connection) -> Vec<String> {
        let mut statement = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .expect("prepare");
        statement
            .query_map([], |row| row.get::<_, String>(0))
            .expect("query")
            .collect::<rusqlite::Result<Vec<_>>>()
            .expect("collect")
    }

    fn column_names(conn: &Connection, table: &str) -> Vec<String> {
        table_columns(conn, table).expect("table_columns")
    }

    fn has_table(conn: &Connection, table: &str) -> bool {
        table_exists(conn, table).expect("table_exists")
    }

    /// (a) 36->37 on a database without `speed_dial_item`: no change, Ok.
    #[test]
    fn step_36_37_without_speed_dial_item_changes_nothing() {
        let conn = mem_db();
        conn.execute_batch(
            "CREATE TABLE speed_dial (id TEXT PRIMARY KEY, title TEXT NOT NULL, `index` INTEGER NOT NULL DEFAULT 0)",
        )
        .expect("create speed_dial");
        conn.execute_batch("INSERT INTO speed_dial (id, title, `index`) VALUES ('a', 'A', 5)")
            .expect("insert");
        let tables_before = table_names(&conn);
        let columns_before = column_names(&conn, "speed_dial");

        assert!(apply_kotlin_logic(&conn, 36, 37).expect("apply"));

        assert_eq!(table_names(&conn), tables_before);
        assert_eq!(column_names(&conn, "speed_dial"), columns_before);
        let title: String = conn
            .query_row("SELECT title FROM speed_dial WHERE id = 'a'", [], |row| {
                row.get(0)
            })
            .expect("row unchanged");
        assert_eq!(title, "A");
        let index: i64 = conn
            .query_row("SELECT `index` FROM speed_dial WHERE id = 'a'", [], |row| {
                row.get(0)
            })
            .expect("index unchanged");
        assert_eq!(index, 5);
    }

    /// (a, edge case) 36->37 on a database without any speed dial table: the
    /// table-existence guard (documented deviation) makes it a no-op; the
    /// literal Kotlin original would fail with "no such table: speed_dial".
    #[test]
    fn step_36_37_without_any_speed_dial_table_is_a_guarded_noop() {
        let conn = mem_db();
        assert!(apply_kotlin_logic(&conn, 36, 37).expect("apply"));
        assert!(table_names(&conn).is_empty());
    }

    /// (b) 36->37 with both `speed_dial_item` and `speed_dial`: merge over the
    /// shared columns, legacy table dropped, `index` column present.
    #[test]
    fn step_36_37_merges_speed_dial_item_into_existing_speed_dial() {
        let conn = mem_db();
        conn.execute_batch("CREATE TABLE speed_dial (id TEXT PRIMARY KEY, title TEXT NOT NULL)")
            .expect("create speed_dial");
        conn.execute_batch(
            "CREATE TABLE speed_dial_item (id TEXT PRIMARY KEY, title TEXT NOT NULL, legacyOnly TEXT)",
        )
        .expect("create speed_dial_item");
        conn.execute_batch("INSERT INTO speed_dial (id, title) VALUES ('keep', 'Current')")
            .expect("insert current");
        conn.execute_batch(
            "INSERT INTO speed_dial_item (id, title, legacyOnly) VALUES ('keep', 'Legacy', 'x'), ('new', 'Added', 'y')",
        )
        .expect("insert legacy");

        assert!(apply_kotlin_logic(&conn, 36, 37).expect("apply"));

        assert!(!has_table(&conn, "speed_dial_item"), "legacy table dropped");
        // INSERT OR IGNORE over the shared columns (id, title): the current pin
        // wins, the missing legacy row is added; `legacyOnly` is not shared.
        let mut statement = conn
            .prepare("SELECT id, title FROM speed_dial ORDER BY id")
            .expect("prepare");
        let rows: Vec<(String, String)> = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .expect("query")
            .collect::<rusqlite::Result<Vec<_>>>()
            .expect("collect");
        assert_eq!(
            rows,
            vec![
                ("keep".to_string(), "Current".to_string()),
                ("new".to_string(), "Added".to_string()),
            ]
        );
        // `index` was missing and is added with DEFAULT 0.
        assert_eq!(
            column_names(&conn, "speed_dial"),
            vec!["id".to_string(), "title".to_string(), "index".to_string()]
        );
        let index: i64 = conn
            .query_row(
                "SELECT `index` FROM speed_dial WHERE id = 'new'",
                [],
                |row| row.get(0),
            )
            .expect("index default");
        assert_eq!(index, 0);
    }

    /// (c) 36->37 with only `speed_dial_item` (no `speed_dial`): rename path.
    #[test]
    fn step_36_37_renames_speed_dial_item_when_speed_dial_is_missing() {
        let conn = mem_db();
        conn.execute_batch(
            "CREATE TABLE speed_dial_item (id TEXT PRIMARY KEY, title TEXT NOT NULL)",
        )
        .expect("create speed_dial_item");
        conn.execute_batch("INSERT INTO speed_dial_item (id, title) VALUES ('legacy', 'Legacy')")
            .expect("insert");

        assert!(apply_kotlin_logic(&conn, 36, 37).expect("apply"));

        assert!(!has_table(&conn, "speed_dial_item"));
        assert!(has_table(&conn, "speed_dial"));
        let title: String = conn
            .query_row(
                "SELECT title FROM speed_dial WHERE id = 'legacy'",
                [],
                |row| row.get(0),
            )
            .expect("row survives the rename");
        assert_eq!(title, "Legacy");
        assert_eq!(
            column_names(&conn, "speed_dial"),
            vec!["id".to_string(), "title".to_string(), "index".to_string()]
        );
    }

    /// (d) 38->39 on a database without `speed_dial`: the guard applies, no
    /// error, nothing changes.
    #[test]
    fn step_38_39_without_speed_dial_is_a_guarded_noop() {
        let conn = mem_db();
        conn.execute_batch("CREATE TABLE song (id TEXT PRIMARY KEY)")
            .expect("create unrelated table");
        let tables_before = table_names(&conn);

        assert!(apply_kotlin_logic(&conn, 38, 39).expect("apply"));

        assert_eq!(table_names(&conn), tables_before);
        assert_eq!(column_names(&conn, "song"), vec!["id".to_string()]);
    }

    /// (e) 38->39 with `speed_dial`: the three columns are added.
    #[test]
    fn step_38_39_adds_missing_columns_to_speed_dial() {
        let conn = mem_db();
        conn.execute_batch(
            "CREATE TABLE speed_dial (id TEXT PRIMARY KEY, title TEXT NOT NULL, `index` INTEGER NOT NULL DEFAULT 0)",
        )
        .expect("create speed_dial");

        assert!(apply_kotlin_logic(&conn, 38, 39).expect("apply"));

        assert_eq!(
            column_names(&conn, "speed_dial"),
            vec![
                "id".to_string(),
                "title".to_string(),
                "index".to_string(),
                "subtitleIds".to_string(),
                "albumId".to_string(),
                "albumName".to_string(),
            ]
        );
    }

    /// (e, guard) 38->39 skips columns that already exist ("Legacy imports can
    /// already contain these columns at version 38") instead of failing with
    /// "duplicate column name".
    #[test]
    fn step_38_39_skips_columns_that_already_exist() {
        let conn = mem_db();
        conn.execute_batch(
            "CREATE TABLE speed_dial (id TEXT PRIMARY KEY, title TEXT NOT NULL, `index` INTEGER NOT NULL DEFAULT 0, albumId TEXT)",
        )
        .expect("create speed_dial");

        assert!(apply_kotlin_logic(&conn, 38, 39).expect("apply"));

        let columns = column_names(&conn, "speed_dial");
        assert_eq!(columns.iter().filter(|c| *c == "albumId").count(), 1);
        assert!(columns.iter().any(|c| c == "subtitleIds"));
        assert!(columns.iter().any(|c| c == "albumName"));
    }

    /// (e, flow) 38->39 normalizes a legacy `speed_dial_item` first (rename),
    /// then adds `index` and the three columns to the renamed table.
    #[test]
    fn step_38_39_normalizes_legacy_table_before_adding_columns() {
        let conn = mem_db();
        conn.execute_batch(
            "CREATE TABLE speed_dial_item (id TEXT PRIMARY KEY, title TEXT NOT NULL)",
        )
        .expect("create speed_dial_item");
        conn.execute_batch("INSERT INTO speed_dial_item (id, title) VALUES ('l', 'Legacy')")
            .expect("insert");

        assert!(apply_kotlin_logic(&conn, 38, 39).expect("apply"));

        assert!(!has_table(&conn, "speed_dial_item"));
        let columns = column_names(&conn, "speed_dial");
        for expected in [
            "id",
            "title",
            "index",
            "subtitleIds",
            "albumId",
            "albumName",
        ] {
            assert!(
                columns.iter().any(|c| c == expected),
                "missing {expected}: {columns:?}"
            );
        }
        let title: String = conn
            .query_row("SELECT title FROM speed_dial WHERE id = 'l'", [], |row| {
                row.get(0)
            })
            .expect("row survives");
        assert_eq!(title, "Legacy");
    }

    /// (f) 37->38 is a deliberate no-op and returns true.
    #[test]
    fn step_37_38_is_a_deliberate_noop() {
        let conn = mem_db();
        conn.execute_batch("CREATE TABLE speed_dial (id TEXT PRIMARY KEY)")
            .expect("create speed_dial");
        let tables_before = table_names(&conn);

        assert!(apply_kotlin_logic(&conn, 37, 38).expect("apply"));

        assert_eq!(table_names(&conn), tables_before);
        assert_eq!(column_names(&conn, "speed_dial"), vec!["id".to_string()]);
    }

    /// (g) 46->47: when `musicVideoType` already exists the SQL is skipped
    /// (it would fail with "duplicate column name" if executed).
    #[test]
    fn step_46_47_skips_sql_when_music_video_type_already_exists() {
        let conn = mem_db();
        conn.execute_batch("CREATE TABLE speed_dial (id TEXT PRIMARY KEY, musicVideoType TEXT)")
            .expect("create speed_dial");

        assert!(apply_kotlin_logic(&conn, 46, 47).expect("apply"));

        assert_eq!(
            column_names(&conn, "speed_dial"),
            vec!["id".to_string(), "musicVideoType".to_string()]
        );
    }

    /// (g) 46->47: when `musicVideoType` is missing the step SQL from
    /// `migrations_data.rs` is executed.
    #[test]
    fn step_46_47_adds_music_video_type_when_missing() {
        let conn = mem_db();
        conn.execute_batch("CREATE TABLE speed_dial (id TEXT PRIMARY KEY)")
            .expect("create speed_dial");

        assert!(apply_kotlin_logic(&conn, 46, 47).expect("apply"));

        assert_eq!(
            column_names(&conn, "speed_dial"),
            vec!["id".to_string(), "musicVideoType".to_string()]
        );
    }

    /// (g, edge case) 46->47 on a database without `speed_dial`: guarded no-op
    /// (documented deviation; the literal original would fail).
    #[test]
    fn step_46_47_without_speed_dial_is_a_guarded_noop() {
        let conn = mem_db();
        assert!(apply_kotlin_logic(&conn, 46, 47).expect("apply"));
        assert!(table_names(&conn).is_empty());
    }

    /// (h) Unknown steps return false - including real but pure-SQL steps of
    /// the chain (50->51) and nonexistent ones.
    #[test]
    fn unknown_steps_return_false() {
        let conn = mem_db();
        assert!(!apply_kotlin_logic(&conn, 50, 51).expect("apply"));
        assert!(!apply_kotlin_logic(&conn, 1, 2).expect("apply"));
        assert!(
            !apply_kotlin_logic(&conn, 37, 36).expect("apply"),
            "reverse direction must not match"
        );
        assert!(table_names(&conn).is_empty());
    }

    /// The handled steps are exactly the ones flagged `has_kotlin_logic` in
    /// `migrations_data.rs`.
    #[test]
    fn handled_steps_match_the_kotlin_logic_flags_of_migrations_data() {
        for step in MIGRATIONS {
            let conn = mem_db();
            let handled =
                apply_kotlin_logic(&conn, step.from_version, step.to_version).expect("apply");
            assert_eq!(
                handled, step.has_kotlin_logic,
                "step {} -> {}",
                step.from_version, step.to_version
            );
        }
    }

    /// The ALTER TABLE statements generated for 38->39 are byte-identical to
    /// the `sql_statements` stored in `migrations_data.rs` (which the runner
    /// must not execute for this step; see the module docs).
    #[test]
    fn generated_38_39_sql_matches_migrations_data() {
        let step = migration(38, 39).expect("step 38 -> 39 is registered");
        let generated = MIGRATION_38_39_COLUMNS
            .iter()
            .map(|column| format!("ALTER TABLE speed_dial ADD COLUMN `{column}` TEXT"))
            .collect::<Vec<_>>();
        let stored = step
            .sql_statements
            .iter()
            .map(|statement| statement.to_string())
            .collect::<Vec<_>>();
        assert_eq!(generated, stored);
    }
}
