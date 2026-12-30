//! Transactional migration runner over the original's migration steps
//! ([`crate::migrations_data`]).
//!
//! Semantics:
//! * The current schema version is read from `PRAGMA user_version`.
//! * The migration path is planned **up front**: contiguity of steps is
//!   verified and steps flagged [`MigrationStep::has_kotlin_logic`] are
//!   rejected unless `allow_kotlin_logic_gaps` is set — so in the strict
//!   default mode **nothing is applied** when the path contains logic this
//!   runner does not reproduce.
//! * Each step runs in its own transaction (like Room): its SQL statements
//!   followed by `PRAGMA user_version = <to_version>`. A failing statement
//!   rolls back the whole step.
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
    /// Steps whose original contains Kotlin logic this runner does not
    /// reproduce. Only non-empty when `allow_kotlin_logic_gaps` was set;
    /// their SQL (if any) was applied but the logic was not.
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
    /// The path contains a step with Kotlin logic and gaps are not allowed.
    KotlinLogicRequired {
        from_version: u32,
        to_version: u32,
    },
    /// No step chain reaches the target version.
    TargetUnreachable {
        target: u32,
        reached: u32,
    },
    /// A SQL statement of a step failed; the step was rolled back.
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
                "migration {from_version} -> {to_version} requires Kotlin logic that is not ported (pass allow_kotlin_logic_gaps to apply SQL only)"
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
/// version to `target_version`.
///
/// With `allow_kotlin_logic_gaps = false` (default semantics) the run is
/// all-or-nothing with respect to planning errors: nothing is applied when
/// the path is non-contiguous, unreachable, or contains Kotlin-logic steps.
pub fn apply_migrations(
    conn: &mut Connection,
    target_version: u32,
    allow_kotlin_logic_gaps: bool,
) -> Result<MigrationOutcome, MigrateError> {
    apply_migrations_with(conn, MIGRATIONS, target_version, allow_kotlin_logic_gaps)
}

/// Like [`apply_migrations`] but over an explicit step list (used by tests
/// and by callers with custom chains).
pub fn apply_migrations_with(
    conn: &mut Connection,
    steps: &[MigrationStep],
    target_version: u32,
    allow_kotlin_logic_gaps: bool,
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
        if step.has_kotlin_logic && !allow_kotlin_logic_gaps {
            return Err(MigrateError::KotlinLogicRequired {
                from_version: step.from_version,
                to_version: step.to_version,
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
        let result = (|| -> rusqlite::Result<()> {
            for statement in step.sql_statements {
                tx.execute_batch(statement)?;
            }
            tx.execute_batch(&format!("PRAGMA user_version = {}", step.to_version))?;
            Ok(())
        })();
        match result {
            Ok(()) => {
                tx.commit().map_err(|e| MigrateError::Sql {
                    from_version: step.from_version,
                    to_version: step.to_version,
                    message: e.to_string(),
                })?;
            }
            Err(e) => {
                let _ = tx.rollback();
                return Err(MigrateError::Sql {
                    from_version: step.from_version,
                    to_version: step.to_version,
                    message: e.to_string(),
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

/// Applies the original's full chain from the database's current version
/// to [`CURRENT_DATABASE_VERSION`].
pub fn migrate_to_current(
    conn: &mut Connection,
    allow_kotlin_logic_gaps: bool,
) -> Result<MigrationOutcome, MigrateError> {
    apply_migrations(conn, CURRENT_DATABASE_VERSION, allow_kotlin_logic_gaps)
}

/// Helper for tests and callers: steps of the original chain as a slice.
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

    #[test]
    fn applies_steps_sequentially_and_advances_user_version() {
        let mut conn = db_at(36);
        let steps = [
            step(36, 37, &["CREATE TABLE t37 (id INTEGER PRIMARY KEY)"]),
            step(37, 38, &["ALTER TABLE t37 ADD COLUMN name TEXT"]),
        ];
        let outcome = apply_migrations_with(&mut conn, &steps, 38, false).expect("migrate");
        assert_eq!(outcome.from_version, 36);
        assert_eq!(outcome.to_version, 38);
        assert_eq!(outcome.applied_steps, 2);
        assert!(outcome.kotlin_logic_steps.is_empty());
        assert_eq!(user_version(&conn), 38);
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='t37'",
                [],
                |r| r.get(0),
            )
            .expect("count");
        assert_eq!(count, 1);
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
        let outcome = apply_migrations_with(&mut conn, &[], 73, false).expect("noop");
        assert_eq!(outcome.applied_steps, 0);
        assert_eq!(user_version(&conn), 73);
    }

    #[test]
    fn downgrade_is_rejected() {
        let mut conn = db_at(73);
        let err = apply_migrations_with(&mut conn, &[], 72, false).unwrap_err();
        assert!(matches!(
            err,
            MigrateError::Version(DatabaseVersionError::Downgrade { .. })
        ));
        assert_eq!(user_version(&conn), 73);
    }

    #[test]
    fn source_below_36_is_rejected() {
        let mut conn = db_at(1);
        let err = apply_migrations_with(&mut conn, &[], 73, false).unwrap_err();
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
        let err = apply_migrations_with(&mut conn, &steps, 39, false).unwrap_err();
        assert!(matches!(
            err,
            MigrateError::Gap {
                expected_from: 37,
                found_from: 38
            }
        ));
        // Nothing was applied.
        assert_eq!(user_version(&conn), 36);
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name='t37'",
                [],
                |r| r.get(0),
            )
            .expect("count");
        assert_eq!(count, 0);
    }

    #[test]
    fn unreachable_target_is_rejected() {
        let mut conn = db_at(36);
        let steps = [step(36, 37, &["CREATE TABLE t37 (id INTEGER)"])];
        let err = apply_migrations_with(&mut conn, &steps, 40, false).unwrap_err();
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
    fn kotlin_logic_step_is_rejected_upfront_by_default() {
        let mut conn = db_at(36);
        let steps = [
            step(36, 37, &["CREATE TABLE t37 (id INTEGER)"]),
            logic_step(37, 38),
        ];
        let err = apply_migrations_with(&mut conn, &steps, 38, false).unwrap_err();
        assert!(matches!(
            err,
            MigrateError::KotlinLogicRequired {
                from_version: 37,
                to_version: 38
            }
        ));
        // Strict mode applies nothing at all.
        assert_eq!(user_version(&conn), 36);
    }

    #[test]
    fn kotlin_logic_steps_are_applied_and_reported_when_allowed() {
        let mut conn = db_at(36);
        let steps = [
            step(36, 37, &["CREATE TABLE t37 (id INTEGER)"]),
            logic_step(37, 38),
        ];
        let outcome = apply_migrations_with(&mut conn, &steps, 38, true).expect("migrate");
        assert_eq!(outcome.applied_steps, 2);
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
        let err = apply_migrations_with(&mut conn, &steps, 37, false).unwrap_err();
        assert!(matches!(
            err,
            MigrateError::Sql {
                from_version: 36,
                to_version: 37,
                ..
            }
        ));
        // The step was rolled back: no table, version unchanged.
        assert_eq!(user_version(&conn), 36);
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name='t37'",
                [],
                |r| r.get(0),
            )
            .expect("count");
        assert_eq!(count, 0);
    }

    #[test]
    fn earlier_steps_stay_committed_when_a_later_step_fails() {
        let mut conn = db_at(36);
        let steps = [
            step(36, 37, &["CREATE TABLE t37 (id INTEGER)"]),
            step(37, 38, &["INVALID SQL HERE"]),
        ];
        let err = apply_migrations_with(&mut conn, &steps, 38, false).unwrap_err();
        assert!(matches!(
            err,
            MigrateError::Sql {
                from_version: 37,
                ..
            }
        ));
        // Room-style per-step transactions: step 1 stays committed.
        assert_eq!(user_version(&conn), 37);
    }
}

#[cfg(test)]
mod real_chain_tests {
    //! Empirical tests against the original's real migration chain and
    //! schema JSONs. They codify the exact, documented boundary of the
    //! port: SQL-only steps run; the 4 Kotlin-logic steps are rejected in
    //! strict mode, and in lenient mode their unguarded SQL can fail on
    //! databases missing the guarded tables.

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
            conn.execute_batch(&entity.create_sql)
                .unwrap_or_else(|e| panic!("create {} failed: {e}", entity.table_name));
        }
        conn.execute_batch("PRAGMA user_version = 36")
            .expect("version");
        conn
    }

    fn current_version(conn: &Connection) -> u32 {
        read_database_info(conn).expect("info").user_version
    }

    #[test]
    fn strict_mode_rejects_the_real_chain_upfront_without_applying_anything() {
        let mut conn = v36_shaped_db();
        let err = apply_migrations(&mut conn, 73, false).unwrap_err();
        // The very first step (36 -> 37, normalizeLegacySpeedDial) carries
        // Kotlin logic, so strict mode refuses before touching the DB.
        assert!(matches!(
            err,
            MigrateError::KotlinLogicRequired {
                from_version: 36,
                to_version: 37
            }
        ));
        assert_eq!(current_version(&conn), 36);
    }

    #[test]
    fn lenient_mode_applies_sql_steps_until_the_first_guarded_step() {
        let mut conn = v36_shaped_db();
        let err = apply_migrations(&mut conn, 73, true).unwrap_err();
        // Empirical fact (2026-12-30): steps 36->37 and 37->38 apply; the
        // guarded SQL of 38->39 (ALTER TABLE speed_dial ...) fails because
        // a v36-shaped database has no speed_dial table — the Kotlin guard
        // that would skip it is not ported.
        match err {
            MigrateError::Sql {
                from_version: 38,
                to_version: 39,
                ref message,
            } => assert!(
                message.contains("speed_dial"),
                "unexpected message: {message}"
            ),
            other => panic!("expected Sql error at 38->39, got {other:?}"),
        }
        // The two SQL-only steps before it stayed committed (Room-style
        // per-step transactions).
        assert_eq!(current_version(&conn), 38);
    }
}
