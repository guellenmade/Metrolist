//! Restore-time validation of the database contained in a backup archive.
//!
//! Combines the db crate's checks into one report for the `song.db` entry
//! of a backup: schema version gate ([`require_supported_backup_database_version`]),
//! Room identity hash reading, `PRAGMA integrity_check`,
//! `PRAGMA foreign_key_check` and the history-stat trigger whitelist
//! ([`check_trigger_whitelist`]) — the checks the original performs in
//! `BackupDatabaseValidation.kt` / `BackupRoomSchemaValidation.kt` before a
//! restore is applied.
//!
//! The identity hash is *read* but not compared against an expected value
//! here (the expected hash depends on the target schema version; comparing
//! is a caller decision once the migration target is known).

use std::error::Error;
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};

use metrolist_db::{
    check_trigger_whitelist, read_database_info, require_supported_backup_database_version,
    validate_connection, DatabaseValidation, DatabaseVersionError, TriggerViolation,
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Full validation report for a restored database.
#[derive(Debug)]
pub struct RestoredDatabaseReport {
    pub user_version: u32,
    pub room_identity_hash: Option<String>,
    pub validation: DatabaseValidation,
    pub trigger_violations: Vec<TriggerViolation>,
}

impl RestoredDatabaseReport {
    /// True when the database may be restored: supported version, clean
    /// integrity/foreign-key checks and no trigger violations.
    pub fn is_acceptable(&self) -> bool {
        require_supported_backup_database_version(self.user_version).is_ok()
            && self.validation.is_valid()
            && self.trigger_violations.is_empty()
    }
}

/// Validation failures that prevent even producing a report.
#[derive(Debug)]
pub enum RestoreValidationError {
    Io(std::io::Error),
    Database(rusqlite::Error),
    Version(DatabaseVersionError),
}

impl fmt::Display for RestoreValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error during restore validation: {e}"),
            Self::Database(e) => write!(f, "database error during restore validation: {e}"),
            Self::Version(e) => write!(f, "{e}"),
        }
    }
}

impl Error for RestoreValidationError {}

impl From<std::io::Error> for RestoreValidationError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<rusqlite::Error> for RestoreValidationError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Database(e)
    }
}

impl From<DatabaseVersionError> for RestoreValidationError {
    fn from(e: DatabaseVersionError) -> Self {
        Self::Version(e)
    }
}

/// Validates the raw `song.db` bytes of a backup archive.
///
/// The bytes are written to a unique temporary file (rusqlite needs a file
/// path), validated read-only, and the temporary file is removed afterwards.
pub fn validate_restored_database(
    db_bytes: &[u8],
) -> Result<RestoredDatabaseReport, RestoreValidationError> {
    let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "metrolist-restore-validate-{}-{unique}.db",
        std::process::id()
    ));
    std::fs::write(&path, db_bytes)?;
    let result = validate_file(&path);
    let _ = std::fs::remove_file(&path);
    result
}

fn validate_file(path: &std::path::Path) -> Result<RestoredDatabaseReport, RestoreValidationError> {
    let conn = rusqlite::Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let info = read_database_info(&conn)?;
    // Version gate first: unsupported versions are hard errors, mirroring
    // requireSupportedBackupDatabaseVersion in the original.
    require_supported_backup_database_version(info.user_version)?;
    let validation = validate_connection(&conn)?;
    let trigger_violations = check_trigger_whitelist(&conn)?;
    Ok(RestoredDatabaseReport {
        user_version: info.user_version,
        room_identity_hash: info.room_identity_hash,
        validation,
        trigger_violations,
    })
}

/// Full report for a backup archive: container, manifest, settings and
/// database validation in one call.
#[derive(Debug)]
pub struct BackupValidationReport {
    pub archive: crate::archive::BackupArchive,
    pub database: Option<RestoredDatabaseReport>,
    /// Decoded legacy `settings.preferences_pb` entries when present and
    /// decodable.
    pub legacy_settings: Option<Vec<(String, crate::legacy_prefs::LegacyValue)>>,
}

impl BackupValidationReport {
    /// True when the archive is restorable: database report acceptable (or
    /// no database — impossible after reading, kept for totality) and no
    /// legacy decode failure.
    pub fn is_restorable(&self) -> bool {
        self.database.as_ref().is_none_or(|r| r.is_acceptable())
    }
}

/// Reads a backup archive and validates its database and legacy settings.
///
/// Container/manifest/settings errors are hard errors; database problems
/// are reported in the returned [`BackupValidationReport`] so callers can
/// inspect them (mirroring the original's staged validation).
pub fn validate_backup_archive(
    bytes: &[u8],
) -> Result<BackupValidationReport, RestoreValidationError> {
    let archive = crate::archive::read_backup_archive(bytes).map_err(|e| {
        RestoreValidationError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            e.to_string(),
        ))
    })?;
    let database = validate_restored_database(&archive.database).map(Some)?;
    let legacy_settings = archive
        .legacy_settings
        .as_deref()
        .map(crate::legacy_prefs::decode_legacy_preferences)
        .transpose()
        .map_err(|e| {
            RestoreValidationError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                e.to_string(),
            ))
        })?;
    Ok(BackupValidationReport {
        archive,
        database,
        legacy_settings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use metrolist_db::{history_exclusion_triggers, CURRENT_DATABASE_VERSION};

    fn create_db(setup: &str) -> Vec<u8> {
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "metrolist-restore-validate-src-{}-{unique}.db",
            std::process::id()
        ));
        let conn = rusqlite::Connection::open(&path).expect("create");
        conn.execute_batch(setup).expect("setup");
        drop(conn);
        let bytes = std::fs::read(&path).expect("read");
        let _ = std::fs::remove_file(&path);
        bytes
    }

    #[test]
    fn valid_database_is_acceptable() {
        let bytes = create_db(&format!(
            "PRAGMA user_version = {CURRENT_DATABASE_VERSION};
             CREATE TABLE room_master_table (identity_hash TEXT NOT NULL);
             INSERT INTO room_master_table (identity_hash) VALUES ('hash-73');
             CREATE TABLE song (id TEXT PRIMARY KEY, title TEXT);"
        ));
        let report = validate_restored_database(&bytes).expect("validate");
        assert_eq!(report.user_version, CURRENT_DATABASE_VERSION);
        assert_eq!(report.room_identity_hash.as_deref(), Some("hash-73"));
        assert!(report.validation.is_valid());
        assert!(report.trigger_violations.is_empty());
        assert!(report.is_acceptable());
    }

    #[test]
    fn legacy_version_1_is_acceptable() {
        let bytes = create_db("PRAGMA user_version = 1; CREATE TABLE song (id TEXT PRIMARY KEY);");
        let report = validate_restored_database(&bytes).expect("validate");
        assert_eq!(report.user_version, 1);
        assert!(report.is_acceptable());
    }

    #[test]
    fn future_version_is_a_hard_error() {
        let bytes = create_db(&format!(
            "PRAGMA user_version = {}; CREATE TABLE t (id INTEGER);",
            CURRENT_DATABASE_VERSION + 1
        ));
        assert!(matches!(
            validate_restored_database(&bytes),
            Err(RestoreValidationError::Version(
                DatabaseVersionError::UnsupportedBackupVersion { .. }
            ))
        ));
    }

    #[test]
    fn foreign_key_violation_makes_report_unacceptable() {
        let bytes = create_db(&format!(
            "PRAGMA user_version = {CURRENT_DATABASE_VERSION};
             PRAGMA foreign_keys = OFF;
             CREATE TABLE parent (id INTEGER PRIMARY KEY);
             CREATE TABLE child (id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES parent(id));
             INSERT INTO child (id, parent_id) VALUES (1, 999);"
        ));
        let report = validate_restored_database(&bytes).expect("validate");
        assert!(!report.validation.foreign_key_violations.is_empty());
        assert!(!report.is_acceptable());
    }

    #[test]
    fn unexpected_trigger_makes_report_unacceptable() {
        let bytes = create_db(&format!(
            "PRAGMA user_version = {CURRENT_DATABASE_VERSION};
             CREATE TABLE t (id INTEGER PRIMARY KEY);
             CREATE TRIGGER evil AFTER INSERT ON t BEGIN SELECT 1; END"
        ));
        let report = validate_restored_database(&bytes).expect("validate");
        assert_eq!(report.trigger_violations.len(), 1);
        assert!(!report.is_acceptable());
    }

    #[test]
    fn whitelisted_trigger_with_exact_sql_is_acceptable() {
        let trigger_sql = &history_exclusion_triggers()["history_exclusion_song_INSERT"];
        let bytes = create_db(&format!(
            "PRAGMA user_version = {CURRENT_DATABASE_VERSION};
             CREATE TABLE song (id TEXT PRIMARY KEY);
             CREATE TABLE history_stat_exclusion (kind TEXT);
             {trigger_sql}"
        ));
        let report = validate_restored_database(&bytes).expect("validate");
        assert!(
            report.trigger_violations.is_empty(),
            "{:?}",
            report.trigger_violations
        );
        assert!(report.is_acceptable());
    }

    #[test]
    fn garbage_bytes_are_an_error() {
        assert!(validate_restored_database(b"not a database").is_err());
    }

    // --- validate_backup_archive (full archive report) ---

    fn sample_manifest() -> crate::manifest::BackupManifest {
        crate::manifest::BackupManifest {
            format_version: 2,
            platform: crate::manifest::BackupPlatform::Desktop,
            database_version: Some(CURRENT_DATABASE_VERSION),
        }
    }

    #[test]
    fn full_archive_report_is_restorable() {
        let db_bytes = create_db(&format!(
            "PRAGMA user_version = {CURRENT_DATABASE_VERSION};
             CREATE TABLE song (id TEXT PRIMARY KEY, title TEXT);"
        ));
        let settings = crate::manifest::PortableSettings {
            format_version: 1,
            entries: vec![crate::manifest::PortableSetting {
                key: "themeMode".to_string(),
                setting_type: crate::manifest::SettingType::String,
                value: "DARK".to_string(),
            }],
        };
        let bytes = crate::writer::write_backup_archive(&crate::writer::BackupArchiveInput {
            manifest: &sample_manifest(),
            settings: Some(&settings),
            database: &db_bytes,
        })
        .expect("write");
        let report = validate_backup_archive(&bytes).expect("validate archive");
        assert!(report.is_restorable());
        assert!(report.database.is_some());
        assert_eq!(report.archive.manifest.format_version, 2);
        assert!(report.archive.settings.is_some());
        assert!(report.legacy_settings.is_none());
    }

    #[test]
    fn legacy_archive_decodes_protobuf_settings() {
        // Build a legacy-style archive manually: manifest v1 + protobuf
        // settings entry + db.
        let db_bytes =
            create_db("PRAGMA user_version = 1; CREATE TABLE song (id TEXT PRIMARY KEY);");
        // protobuf: entry key "themeMode", value string field 5 "DARK"
        let mut value_payload = vec![0x2a, 0x04]; // field 5, wire 2, len 4
        value_payload.extend_from_slice(b"DARK");
        let mut inner = vec![0x0a, 0x09]; // field 1, wire 2, len 9
        inner.extend_from_slice(b"themeMode");
        inner.push(0x12); // field 2, wire 2
        inner.push(value_payload.len() as u8);
        inner.extend_from_slice(&value_payload);
        let mut entry = vec![0x0a, inner.len() as u8]; // top-level field 1, wire 2
        entry.extend_from_slice(&inner);

        let cursor = std::io::Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(cursor);
        let options = zip::write::FileOptions::<'static, ()>::DEFAULT;
        use std::io::Write;
        writer
            .start_file(crate::manifest::BACKUP_MANIFEST_ENTRY, options)
            .unwrap();
        writer
            .write_all(br#"{"formatVersion":1,"platform":"ANDROID","databaseVersion":1}"#)
            .unwrap();
        writer
            .start_file(crate::manifest::LEGACY_SETTINGS_ENTRY, options)
            .unwrap();
        writer.write_all(&entry).unwrap();
        writer
            .start_file(crate::manifest::BACKUP_DATABASE_ENTRY, options)
            .unwrap();
        writer.write_all(&db_bytes).unwrap();
        let bytes = writer.finish().unwrap().into_inner();

        let report = validate_backup_archive(&bytes).expect("validate archive");
        assert!(report.is_restorable());
        let legacy = report.legacy_settings.expect("legacy decoded");
        assert_eq!(legacy.len(), 1);
        assert_eq!(legacy[0].0, "themeMode");
        assert_eq!(
            legacy[0].1,
            crate::legacy_prefs::LegacyValue::String("DARK".to_string())
        );
    }

    #[test]
    fn legacy_archive_with_broken_protobuf_is_an_error() {
        let db_bytes =
            create_db("PRAGMA user_version = 1; CREATE TABLE song (id TEXT PRIMARY KEY);");
        let cursor = std::io::Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(cursor);
        let options = zip::write::FileOptions::<'static, ()>::DEFAULT;
        use std::io::Write;
        writer
            .start_file(crate::manifest::BACKUP_MANIFEST_ENTRY, options)
            .unwrap();
        writer
            .write_all(br#"{"formatVersion":1,"platform":"ANDROID","databaseVersion":1}"#)
            .unwrap();
        writer
            .start_file(crate::manifest::LEGACY_SETTINGS_ENTRY, options)
            .unwrap();
        writer.write_all(&[0xff, 0xff, 0xff]).unwrap(); // broken protobuf
        writer
            .start_file(crate::manifest::BACKUP_DATABASE_ENTRY, options)
            .unwrap();
        writer.write_all(&db_bytes).unwrap();
        let bytes = writer.finish().unwrap().into_inner();
        assert!(validate_backup_archive(&bytes).is_err());
    }
}
