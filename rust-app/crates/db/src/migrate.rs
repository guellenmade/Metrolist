//! Transactional migration runner over the original's migration steps
//! ([`crate::migrations_data`]).
//!
//! Semantics:
//! * The current schema version is read from `PRAGMA user_version`.
//! * The migration path is planned **up front**: contiguity of steps and
//!   reachability of the target are verified before anything is applied.
//! * Steps flagged [`MigrationStep::has_kotlin_logic`] are executed via
//!   [`crate::migration_logic::apply_kotlin_logic`] **instead of** their
//!   `sql_statements` — the logic functions run the guarded SQL themselves,
//!   so executing both would double-apply (e.g. "duplicate column name").
//!   A flagged step the logic module does not handle fails with
//!   [`MigrateError::KotlinLogicRequired`] and is rolled back.
//! * Each step runs in its own transaction (like Room): its statements (or
//!   logic call) followed by `PRAGMA user_version = <to_version>`. A failing
//!   statement rolls back the whole step; earlier steps stay committed.
//! * Source versions below 36 are rejected: the original handles those via
//!   the legacy backup conversion path (`legacyBackupDataMigrations`),
//!   which is not ported yet (documented open point).

use std::error::Error;
use std::fmt;

use rusqlite::Connection;

use crate::migrations_data::{migrations_from, MigrationStep, MIGRATIONS};
use crate::version::{read_database_info, DatabaseVersionError, CURRENT_DATABASE_VERSION};

/// Oldest schema version the ported migration chain starts at.
pub const MIN_MIGRATABLE_VERSION: u32 = 36;

/// Outcome of a migration run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationOutcome {
    pub from_version: u32,
    pub to_version: u32,
    pub applied_steps: usize,
    /// Steps whose Kotlin logic was applied via
    /// [`crate::migration_logic::apply_kotlin_logic`] (instead of their
    /// `sql_statements`).
    pub kotlin_logic_steps: Vec<(u32, u32)>,
}

/// Migration failures.
#[derive(Debug)]
pub enum MigrateError {
    Version(DatabaseVersionError),
    /// No migration path exists from the current version (below 36).
    UnsupportedSourceVersion {
        found: u32,
    },
    /// The step chain is not contiguous.
    Gap {
        expected_from: u32,
        found_from: u32,
    },
    /// A flagged step is not handled by [`crate::migration_logic`].
    KotlinLogicRequired {
        from_version: u32,
        to_version: u32,
    },
    /// No step chain reaches the target version.
    TargetUnreachable {
        target: u32,
        reached: u32,
    },
    /// A statement or logic call of a step failed; the step was rolled back.
    Sql {
        from_version: u32,
        to_version: u32,
        message: String,
    },
}

impl fmt::Display for MigrateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Version(e) => write!(f, "{e}"),
            Self::UnsupportedSourceVersion { found } => write!(
                f,
                "no ported migration path from version {found} (chain starts at {MIN_MIGRATABLE_VERSION}; legacy conversion not ported)"
            ),
            Self::Gap {
                expected_from,
                found_from,
            } => write!(
                f,
                "migration chain gap: expected step from {expected_from}, found {found_from}"
            ),
            Self::KotlinLogicRequired {
                from_version,
                to_version,
            } => write!(
                f,
                "migration {from_version} -> {to_version} is flagged as Kotlin logic but migration_logic does not handle it"
            ),
            Self::TargetUnreachable { target, reached } => {
                write!(f, "migration target {target} unreachable, reached {reached}")
            }
            Self::Sql {
                from_version,
                to_version,
                message,
            } => write!(
                f,
                "migration {from_version} -> {to_version} failed (rolled back): {message}"
            ),
        }
    }
}

impl Error for MigrateError {}

impl From<DatabaseVersionError> for MigrateError {
    fn from(e: DatabaseVersionError) -> Self {
        Self::Version(e)
    }
}

/// Plans and applies all migration steps from the database's current
/// version to `target_version` using the original's chain ([`MIGRATIONS`]).
pub fn apply_migrations(
    conn: &mut Connection,
    target_version: u32,
) -> Result<MigrationOutcome, MigrateError> {
    apply_migrations_with(conn, MIGRATIONS, target_version)
}

/// Like [`apply_migrations`] but over an explicit step list (used by tests
/// and by callers with custom chains).
///
/// Planning errors (non-contiguous or unreachable path) are detected before
/// anything is applied. Flagged steps run their ported Kotlin logic; a
/// flagged step the logic module does not handle fails at execution and is
/// rolled back (earlier steps stay committed, Room-style).
pub fn apply_migrations_with(
    conn: &mut Connection,
    steps: &[MigrationStep],
    target_version: u32,
) -> Result<MigrationOutcome, MigrateError> {
    let current = read_database_info(conn)
        .map_err(|e| MigrateError::Sql {
            from_version: 0,
            to_version: 0,
            message: e.to_string(),
        })?
        .user_version;

    if current > target_version {
        return Err(MigrateError::Version(DatabaseVersionError::Downgrade {
            found: current,
            supported: target_version,
        }));
    }
    if current == target_version {
        return Ok(MigrationOutcome {
            from_version: current,
            to_version: current,
            applied_steps: 0,
            kotlin_logic_steps: Vec::new(),
        });
    }
    if current < MIN_MIGRATABLE_VERSION {
        return Err(MigrateError::UnsupportedSourceVersion { found: current });
    }

    // Plan the path up front.
    let mut path: Vec<&MigrationStep> = Vec::new();
    let mut expected_from = current;
    for step in steps
        .iter()
        .filter(|s| s.from_version >= current && s.to_version <= target_version)
    {
        if step.from_version != expected_from {
            return Err(MigrateError::Gap {
                expected_from,
                found_from: step.from_version,
            });
        }
        expected_from = step.to_version;
        path.push(step);
    }
    if expected_from != target_version {
        return Err(MigrateError::TargetUnreachable {
            target: target_version,
            reached: expected_from,
        });
    }

    // Apply the planned path step by step, each in its own transaction.
    let mut kotlin_logic_steps = Vec::new();
    let mut applied_steps = 0;
    for step in path {
        let tx = conn.transaction().map_err(|e| MigrateError::Sql {
            from_version: step.from_version,
            to_version: step.to_version,
            message: e.to_string(),
        })?;
        let result = run_step(&tx, step);
        match result {
            Ok(()) => {
                tx.commit().map_err(|e| MigrateError::Sql {
                    from_version: step.from_version,
                    to_version: step.to_version,
                    message: e.to_string(),
                })?;
            }
            Err(StepError::Sql(e)) => {
                let _ = tx.rollback();
                return Err(MigrateError::Sql {
                    from_version: step.from_version,
                    to_version: step.to_version,
                    message: e.to_string(),
                });
            }
            Err(StepError::LogicNotHandled) => {
                let _ = tx.rollback();
                return Err(MigrateError::KotlinLogicRequired {
                    from_version: step.from_version,
                    to_version: step.to_version,
                });
            }
        }
        if step.has_kotlin_logic {
            kotlin_logic_steps.push((step.from_version, step.to_version));
        }
        applied_steps += 1;
    }

    Ok(MigrationOutcome {
        from_version: current,
        to_version: target_version,
        applied_steps,
        kotlin_logic_steps,
    })
}

/// Internal step execution error, mapped to [`MigrateError`] by the caller.
enum StepError {
    Sql(rusqlite::Error),
    LogicNotHandled,
}

/// Runs one step inside its transaction: ported Kotlin logic for flagged
/// steps (which execute their guarded SQL themselves), plain SQL otherwise,
/// then the version bump.
fn run_step(tx: &rusqlite::Transaction<'_>, step: &MigrationStep) -> Result<(), StepError> {
    if step.has_kotlin_logic {
        let handled =
            crate::migration_logic::apply_kotlin_logic(tx, step.from_version, step.to_version)
                .map_err(StepError::Sql)?;
        if !handled {
            return Err(StepError::LogicNotHandled);
        }
    } else {
        for statement in step.sql_statements {
            tx.execute_batch(statement).map_err(StepError::Sql)?;
        }
    }
    tx.execute_batch(&format!("PRAGMA user_version = {}", step.to_version))
        .map_err(StepError::Sql)?;
    Ok(())
}

/// Applies the original's full chain from the database's current version
/// to [`CURRENT_DATABASE_VERSION`].
pub fn migrate_to_current(conn: &mut Connection) -> Result<MigrationOutcome, MigrateError> {
    apply_migrations(conn, CURRENT_DATABASE_VERSION)
}

/// The original's step chain as a slice.
pub fn original_steps() -> &'static [MigrationStep] {
    MIGRATIONS
}

/// Iterator helper re-exported for convenience.
pub fn steps_from(from_version: u32) -> impl Iterator<Item = &'static MigrationStep> {
    migrations_from(from_version)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(from: u32, to: u32, sql: &'static [&'static str]) -> MigrationStep {
        MigrationStep {
            from_version: from,
            to_version: to,
            sql_statements: sql,
            has_kotlin_logic: false,
        }
    }

    fn logic_step(from: u32, to: u32) -> MigrationStep {
        MigrationStep {
            from_version: from,
            to_version: to,
            sql_statements: &[],
            has_kotlin_logic: true,
        }
    }

    fn db_at(version: u32) -> Connection {
        let conn = Connection::open_in_memory().expect("db");
        conn.execute_batch(&format!("PRAGMA user_version = {version}"))
            .expect("set version");
        conn
    }

    fn user_version(conn: &Connection) -> u32 {
        read_database_info(conn).expect("info").user_version
    }

    fn table_exists(conn: &Connection, name: &str) -> bool {
        conn.query_row(
            "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type='table' AND name=?1",
            [name],
            |r| r.get(0),
        )
        .expect("query")
    }

    #[test]
    fn applies_steps_sequentially_and_advances_user_version() {
        let mut conn = db_at(36);
        let steps = [
            step(36, 37, &["CREATE TABLE t37 (id INTEGER PRIMARY KEY)"]),
            step(37, 38, &["ALTER TABLE t37 ADD COLUMN name TEXT"]),
        ];
        let outcome = apply_migrations_with(&mut conn, &steps, 38).expect("migrate");
        assert_eq!(outcome.from_version, 36);
        assert_eq!(outcome.to_version, 38);
        assert_eq!(outcome.applied_steps, 2);
        assert!(outcome.kotlin_logic_steps.is_empty());
        assert_eq!(user_version(&conn), 38);
        assert!(table_exists(&conn, "t37"));
        let cols: i64 = conn
            .query_row("SELECT COUNT(*) FROM pragma_table_info('t37')", [], |r| {
                r.get(0)
            })
            .expect("cols");
        assert_eq!(cols, 2);
    }

    #[test]
    fn noop_when_already_at_target() {
        let mut conn = db_at(73);
        let outcome = apply_migrations_with(&mut conn, &[], 73).expect("noop");
        assert_eq!(outcome.applied_steps, 0);
        assert_eq!(user_version(&conn), 73);
    }

    #[test]
    fn downgrade_is_rejected() {
        let mut conn = db_at(73);
        let err = apply_migrations_with(&mut conn, &[], 72).unwrap_err();
        assert!(matches!(
            err,
            MigrateError::Version(DatabaseVersionError::Downgrade { .. })
        ));
        assert_eq!(user_version(&conn), 73);
    }

    #[test]
    fn source_below_36_is_rejected() {
        let mut conn = db_at(1);
        let err = apply_migrations_with(&mut conn, &[], 73).unwrap_err();
        assert!(matches!(
            err,
            MigrateError::UnsupportedSourceVersion { found: 1 }
        ));
    }

    #[test]
    fn chain_gap_is_rejected_before_applying_anything() {
        let mut conn = db_at(36);
        let steps = [
            step(36, 37, &["CREATE TABLE t37 (id INTEGER)"]),
            step(38, 39, &["CREATE TABLE t39 (id INTEGER)"]), // gap: 37->38 missing
        ];
        let err = apply_migrations_with(&mut conn, &steps, 39).unwrap_err();
        assert!(matches!(
            err,
            MigrateError::Gap {
                expected_from: 37,
                found_from: 38
            }
        ));
        assert_eq!(user_version(&conn), 36);
        assert!(!table_exists(&conn, "t37"));
    }

    #[test]
    fn unreachable_target_is_rejected() {
        let mut conn = db_at(36);
        let steps = [step(36, 37, &["CREATE TABLE t37 (id INTEGER)"])];
        let err = apply_migrations_with(&mut conn, &steps, 40).unwrap_err();
        assert!(matches!(
            err,
            MigrateError::TargetUnreachable {
                target: 40,
                reached: 37
            }
        ));
        assert_eq!(user_version(&conn), 36);
    }

    #[test]
    fn unhandled_logic_step_fails_at_execution_and_rolls_back() {
        // 60->61 is flagged as Kotlin logic but migration_logic does not
        // handle it (it only knows 36->37, 37->38, 38->39, 46->47).
        let mut conn = db_at(60);
        let steps = [MigrationStep {
            from_version: 60,
            to_version: 61,
            sql_statements: &[],
            has_kotlin_logic: true,
        }];
        let err = apply_migrations_with(&mut conn, &steps, 61).unwrap_err();
        assert!(matches!(
            err,
            MigrateError::KotlinLogicRequired {
                from_version: 60,
                to_version: 61
            }
        ));
        assert_eq!(user_version(&conn), 60);
    }

    #[test]
    fn handled_logic_step_is_applied_and_reported() {
        let mut conn = db_at(37);
        // 37->38 is the original's deliberate no-op, handled by
        // migration_logic.
        let steps = [logic_step(37, 38)];
        let outcome = apply_migrations_with(&mut conn, &steps, 38).expect("migrate");
        assert_eq!(outcome.applied_steps, 1);
        assert_eq!(outcome.kotlin_logic_steps, vec![(37, 38)]);
        assert_eq!(user_version(&conn), 38);
    }

    #[test]
    fn failing_statement_rolls_back_its_step() {
        let mut conn = db_at(36);
        let steps = [step(
            36,
            37,
            &["CREATE TABLE t37 (id INTEGER)", "THIS IS NOT VALID SQL"],
        )];
        let err = apply_migrations_with(&mut conn, &steps, 37).unwrap_err();
        assert!(matches!(
            err,
            MigrateError::Sql {
                from_version: 36,
                to_version: 37,
                ..
            }
        ));
        assert_eq!(user_version(&conn), 36);
        assert!(!table_exists(&conn, "t37"));
    }

    #[test]
    fn earlier_steps_stay_committed_when_a_later_step_fails() {
        let mut conn = db_at(36);
        let steps = [
            step(36, 37, &["CREATE TABLE t37 (id INTEGER)"]),
            step(37, 38, &["INVALID SQL HERE"]),
        ];
        let err = apply_migrations_with(&mut conn, &steps, 38).unwrap_err();
        assert!(matches!(
            err,
            MigrateError::Sql {
                from_version: 37,
                ..
            }
        ));
        assert_eq!(user_version(&conn), 37);
    }
}

#[cfg(test)]
mod real_chain_tests {
    //! Empirical tests against the original's real migration chain and
    //! schema JSONs. They codify the exact, current boundary of the port.

    use super::*;
    use crate::schema::load_schema;
    use std::path::Path;

    fn schemas_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../shared/schemas/com.metrolist.shared.db.MusicDatabase")
    }

    fn v36_shaped_db() -> Connection {
        let schema = load_schema(&schemas_dir(), 36).expect("load 36.json");
        let conn = Connection::open_in_memory().expect("db");
        for entity in &schema.entities {
            // Room's schema JSON stores createSql with a ${TABLE_NAME}
            // placeholder that Room substitutes at runtime; substitute it
            // the same way or every table would be created under the
            // literal placeholder name.
            let sql = entity
                .create_sql
                .replace("${TABLE_NAME}", &entity.table_name);
            conn.execute_batch(&sql)
                .unwrap_or_else(|e| panic!("create {} failed: {e}", entity.table_name));
        }
        conn.execute_batch("PRAGMA user_version = 36")
            .expect("version");
        conn
    }

    fn current_version(conn: &Connection) -> u32 {
        read_database_info(conn).expect("info").user_version
    }

    fn table_exists(conn: &Connection, name: &str) -> bool {
        conn.query_row(
            "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type='table' AND name=?1",
            [name],
            |r| r.get(0),
        )
        .expect("query")
    }

    #[test]
    fn real_chain_36_to_73_runs_completely() {
        let mut conn = v36_shaped_db();
        let outcome = apply_migrations(&mut conn, 73).expect("real chain");
        assert_eq!(outcome.from_version, 36);
        assert_eq!(outcome.to_version, 73);
        assert_eq!(outcome.applied_steps, 37);
        assert_eq!(
            outcome.kotlin_logic_steps,
            vec![(36, 37), (37, 38), (38, 39), (46, 47)]
        );
        assert_eq!(current_version(&conn), 73);

        // Spot-check schema facts introduced by late migrations.
        assert!(table_exists(&conn, "song_analysis")); // created by 72->73
        let event_cols: i64 = conn
            .query_row("SELECT COUNT(*) FROM pragma_table_info('event')", [], |r| {
                r.get(0)
            })
            .expect("event cols");
        assert!(event_cols >= 7, "event should have its migrated columns");

        // Strong equivalence check: the migrated table set must match the
        // entity set of the original's 73.json schema export.
        let target = load_schema(&schemas_dir(), 73).expect("load 73.json");
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table'")
            .expect("prepare");
        let actual: std::collections::HashSet<String> = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .expect("query")
            .filter_map(|r| r.ok())
            .filter(|n| {
                n != "room_master_table" && n != "sqlite_sequence" && n != "android_metadata"
            })
            .collect();
        let expected: std::collections::HashSet<String> = target
            .entities
            .iter()
            .map(|e| e.table_name.clone())
            .collect();
        assert_eq!(
            actual, expected,
            "migrated table set must equal the 73.json entity set"
        );
    }
}
