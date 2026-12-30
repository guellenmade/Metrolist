//! Database version gate compatible with the Kotlin original.
//!
//! The original (`MusicDatabase.kt`, `DatabaseDowngradeException.kt`,
//! `BackupRoomSchemaValidation.kt`) leads the schema version as
//! `PRAGMA user_version` with `DATABASE_VERSION = 73`:
//!
//! * Opening a database **newer** than the supported version fails with a
//!   downgrade error (`DatabaseDowngradeException`); older databases are
//!   migrated upward.
//! * Restoring a **backup** accepts database version **1** (legacy) or
//!   **36..=73**; anything else is rejected
//!   (`requireSupportedBackupDatabaseVersion`).
//! * The Room identity hash (`room_master_table.identity_hash`) is read
//!   when present to validate restored databases against the expected
//!   schema.

use std::error::Error;
use std::fmt;

use rusqlite::Connection;

/// Schema version of the current original (`DATABASE_VERSION = 73`).
pub const CURRENT_DATABASE_VERSION: u32 = 73;

/// Oldest schema version (besides the legacy version 1) that a backup
/// restore accepts (`requireSupportedBackupDatabaseVersion`).
pub const MIN_BACKUP_DATABASE_VERSION: u32 = 36;

/// Legacy backup database version that is always accepted on restore.
pub const LEGACY_BACKUP_DATABASE_VERSION: u32 = 1;

/// Version gate failures, mirroring the original's exception types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DatabaseVersionError {
    /// The database is newer than the supported schema version
    /// (`DatabaseDowngradeException`).
    Downgrade { found: u32, supported: u32 },
    /// A backup database version is not supported for restore
    /// (`requireSupportedBackupDatabaseVersion`).
    UnsupportedBackupVersion { found: u32 },
}

impl fmt::Display for DatabaseVersionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Downgrade { found, supported } => write!(
                f,
                "database version {found} is newer than the supported version {supported}"
            ),
            Self::UnsupportedBackupVersion { found } => write!(
                f,
                "backup database version {found} is not supported (expected {LEGACY_BACKUP_DATABASE_VERSION} or {MIN_BACKUP_DATABASE_VERSION}..={CURRENT_DATABASE_VERSION})"
            ),
        }
    }
}

impl Error for DatabaseVersionError {}

/// Checks a database version before opening it for normal use.
///
/// Mirrors `checkDatabaseVersion`: only databases *newer* than the
/// supported version are rejected; older ones are migrated upward.
pub fn check_database_version(version: u32) -> Result<(), DatabaseVersionError> {
    if version > CURRENT_DATABASE_VERSION {
        return Err(DatabaseVersionError::Downgrade {
            found: version,
            supported: CURRENT_DATABASE_VERSION,
        });
    }
    Ok(())
}

/// Checks a backup database version before restore.
///
/// Mirrors `requireSupportedBackupDatabaseVersion`: version 1 (legacy) or
/// 36..=73 are accepted, everything else is rejected.
pub fn require_supported_backup_database_version(version: u32) -> Result<(), DatabaseVersionError> {
    if version == LEGACY_BACKUP_DATABASE_VERSION
        || (MIN_BACKUP_DATABASE_VERSION..=CURRENT_DATABASE_VERSION).contains(&version)
    {
        Ok(())
    } else {
        Err(DatabaseVersionError::UnsupportedBackupVersion { found: version })
    }
}

/// Schema information read from a database file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseInfo {
    /// `PRAGMA user_version` — the Room schema version.
    pub user_version: u32,
    /// `room_master_table.identity_hash` when the Room master table exists.
    pub room_identity_hash: Option<String>,
}

/// Reads [`DatabaseInfo`] from an open connection.
pub fn read_database_info(conn: &Connection) -> rusqlite::Result<DatabaseInfo> {
    let user_version: u32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let room_identity_hash = read_room_identity_hash(conn)?;
    Ok(DatabaseInfo {
        user_version,
        room_identity_hash,
    })
}

/// Reads the Room identity hash if the `room_master_table` exists.
fn read_room_identity_hash(conn: &Connection) -> rusqlite::Result<Option<String>> {
    let table_exists: bool = conn.query_row(
        "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'room_master_table'",
        [],
        |row| row.get(0),
    )?;
    if !table_exists {
        return Ok(None);
    }
    let hash: Option<String> = conn.query_row(
        "SELECT identity_hash FROM room_master_table LIMIT 1",
        [],
        |row| row.get(0),
    )?;
    Ok(hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection_with_version(version: u32) -> Connection {
        let conn = Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch(&format!("PRAGMA user_version = {version}"))
            .expect("set user_version");
        conn
    }

    #[test]
    fn accepts_current_and_older_versions_for_open() {
        for version in [0, 1, 36, 52, 73] {
            assert!(check_database_version(version).is_ok(), "version {version}");
        }
    }

    #[test]
    fn rejects_newer_database_as_downgrade() {
        assert_eq!(
            check_database_version(74),
            Err(DatabaseVersionError::Downgrade {
                found: 74,
                supported: 73
            })
        );
        assert!(matches!(
            check_database_version(100),
            Err(DatabaseVersionError::Downgrade { found: 100, .. })
        ));
    }

    #[test]
    fn backup_restore_accepts_legacy_and_36_to_73() {
        for version in [1, 36, 37, 52, 73] {
            assert!(
                require_supported_backup_database_version(version).is_ok(),
                "version {version}"
            );
        }
    }

    #[test]
    fn backup_restore_rejects_unsupported_versions() {
        for version in [0, 2, 35, 74, 100] {
            assert_eq!(
                require_supported_backup_database_version(version),
                Err(DatabaseVersionError::UnsupportedBackupVersion { found: version }),
                "version {version}"
            );
        }
    }

    #[test]
    fn reads_user_version_from_database() {
        let conn = connection_with_version(73);
        let info = read_database_info(&conn).expect("read info");
        assert_eq!(info.user_version, 73);
        assert_eq!(info.room_identity_hash, None);
    }

    #[test]
    fn reads_room_identity_hash_when_present() {
        let conn = connection_with_version(73);
        conn.execute_batch(
            "CREATE TABLE room_master_table (identity_hash TEXT NOT NULL);
             INSERT INTO room_master_table (identity_hash) VALUES ('abc123');",
        )
        .expect("create room master table");
        let info = read_database_info(&conn).expect("read info");
        assert_eq!(info.room_identity_hash.as_deref(), Some("abc123"));
    }

    #[test]
    fn error_display_matches_original_wording() {
        let err = check_database_version(74).unwrap_err();
        assert_eq!(
            err.to_string(),
            "database version 74 is newer than the supported version 73"
        );
        let err = require_supported_backup_database_version(35).unwrap_err();
        assert!(err.to_string().contains("backup database version 35"));
    }
}
