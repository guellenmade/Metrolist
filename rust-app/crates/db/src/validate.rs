//! Database validation compatible with the original's backup validation
//! (`BackupDatabaseValidation.kt`): `PRAGMA integrity_check` and
//! `PRAGMA foreign_key_check` plus the schema version gate from
//! [`crate::version`].
//!
//! The original additionally checks a trigger whitelist
//! (`HISTORY_EXCLUSION_TRIGGERS`) and the Room identity hash against the
//! expected schema; the identity hash reading is implemented in
//! [`crate::version`], the trigger whitelist check is not yet ported
//! (documented open point).

use rusqlite::Connection;

/// One row of `PRAGMA foreign_key_check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignKeyViolation {
    /// Table containing the violating row.
    pub table: String,
    /// Rowid of the violating row (null in SQLite for WITHOUT ROWID tables;
    /// represented as `None` here).
    pub rowid: Option<i64>,
    /// Name of the parent table referenced by the foreign key.
    pub parent: String,
    /// Index of the foreign key definition on the child table.
    pub fkid: i64,
}

/// Result of validating a database file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseValidation {
    /// True when `PRAGMA integrity_check` returned exactly one `ok` row.
    pub integrity_ok: bool,
    /// Error messages reported by `PRAGMA integrity_check` (empty when ok).
    pub integrity_errors: Vec<String>,
    /// Rows reported by `PRAGMA foreign_key_check` (empty when clean).
    pub foreign_key_violations: Vec<ForeignKeyViolation>,
}

impl DatabaseValidation {
    /// True when both checks are clean.
    pub fn is_valid(&self) -> bool {
        self.integrity_ok && self.foreign_key_violations.is_empty()
    }
}

/// Runs `PRAGMA integrity_check` and `PRAGMA foreign_key_check` on an open
/// connection.
pub fn validate_connection(conn: &Connection) -> rusqlite::Result<DatabaseValidation> {
    let mut integrity_errors = Vec::new();
    {
        let mut stmt = conn.prepare("PRAGMA integrity_check")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            integrity_errors.push(row?);
        }
    }
    // SQLite reports a healthy database as exactly one row containing "ok".
    let integrity_ok = integrity_errors.len() == 1 && integrity_errors[0] == "ok";
    if integrity_ok {
        integrity_errors.clear();
    }

    let mut foreign_key_violations = Vec::new();
    {
        let mut stmt = conn.prepare("PRAGMA foreign_key_check")?;
        let rows = stmt.query_map([], |row| {
            Ok(ForeignKeyViolation {
                table: row.get(0)?,
                rowid: row.get(1)?,
                parent: row.get(2)?,
                fkid: row.get(3)?,
            })
        })?;
        for row in rows {
            foreign_key_violations.push(row?);
        }
    }

    Ok(DatabaseValidation {
        integrity_ok,
        integrity_errors,
        foreign_key_violations,
    })
}

/// Opens a database file read-only and validates it.
pub fn validate_database_file(path: &std::path::Path) -> rusqlite::Result<DatabaseValidation> {
    let conn = Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    validate_connection(&conn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_db_path(test: &str) -> std::path::PathBuf {
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "metrolist-dbvalidate-test-{}-{test}-{unique}.db",
            std::process::id()
        ))
    }

    #[test]
    fn valid_database_passes_both_checks() {
        let path = temp_db_path("valid");
        {
            let conn = Connection::open(&path).expect("create");
            conn.execute_batch(
                "PRAGMA foreign_keys = ON;
                 CREATE TABLE parent (id INTEGER PRIMARY KEY);
                 CREATE TABLE child (id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES parent(id));
                 INSERT INTO parent (id) VALUES (1);
                 INSERT INTO child (id, parent_id) VALUES (1, 1);",
            )
            .expect("schema");
        }
        let validation = validate_database_file(&path).expect("validate");
        assert!(validation.integrity_ok, "{:?}", validation.integrity_errors);
        assert!(validation.integrity_errors.is_empty());
        assert!(validation.foreign_key_violations.is_empty());
        assert!(validation.is_valid());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn foreign_key_violations_are_reported() {
        let path = temp_db_path("fk");
        {
            let conn = Connection::open(&path).expect("create");
            // Insert the violating row with enforcement off, then check.
            conn.execute_batch(
                "PRAGMA foreign_keys = OFF;
                 CREATE TABLE parent (id INTEGER PRIMARY KEY);
                 CREATE TABLE child (id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES parent(id));
                 INSERT INTO child (id, parent_id) VALUES (1, 999);",
            )
            .expect("schema");
        }
        let validation = validate_database_file(&path).expect("validate");
        assert!(validation.integrity_ok);
        assert_eq!(validation.foreign_key_violations.len(), 1);
        let violation = &validation.foreign_key_violations[0];
        assert_eq!(violation.table, "child");
        assert_eq!(violation.parent, "parent");
        assert!(!validation.is_valid());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn truncated_database_is_rejected() {
        let path = temp_db_path("truncated");
        {
            let conn = Connection::open(&path).expect("create");
            conn.execute_batch("CREATE TABLE t (id INTEGER PRIMARY KEY, data TEXT);")
                .expect("schema");
            for i in 0..500 {
                conn.execute(
                    "INSERT INTO t (data) VALUES (?1)",
                    [format!("row-{i}-{}", "x".repeat(200))],
                )
                .expect("insert");
            }
        }
        // Truncate the file mid-content: the header survives, the b-tree
        // does not. Either opening/validating fails or integrity_check
        // reports corruption — both mean the database is rejected.
        let len = std::fs::metadata(&path).expect("metadata").len();
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .expect("open rw");
        file.set_len(len / 2).expect("truncate");
        drop(file);

        match validate_database_file(&path) {
            Err(_) => {} // opening/validation failed: rejected
            Ok(validation) => assert!(
                !validation.integrity_ok,
                "truncated db must not pass integrity_check: {validation:?}"
            ),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn missing_file_is_an_error() {
        let path = temp_db_path("missing");
        assert!(validate_database_file(&path).is_err());
    }
}
