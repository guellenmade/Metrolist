//! Writing backup ZIP archives compatible with the original's format.
//!
//! Counterpart to [`crate::archive::read_backup_archive`]: serializes
//! `backup.json` ([`BackupManifest`]), optional `settings.json`
//! ([`PortableSettings`]) and `song.db` into a deflated ZIP while
//! enforcing the original's [`limits`]. Round-trip tested against the
//! reader.

use std::io::Write;

use zip::write::FileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::archive::ArchiveError;
use crate::manifest::{
    limits, validate_manifest, validate_portable_settings, BackupManifest, PortableSettings,
    BACKUP_DATABASE_ENTRY, BACKUP_MANIFEST_ENTRY, BACKUP_SETTINGS_ENTRY,
};

/// Input for [`write_backup_archive`].
pub struct BackupArchiveInput<'a> {
    pub manifest: &'a BackupManifest,
    /// `None` writes a legacy-style archive without `settings.json`.
    pub settings: Option<&'a PortableSettings>,
    /// Raw bytes of the `song.db` entry (a SQLite snapshot in practice).
    pub database: &'a [u8],
}

/// Checks one entry size against its limit (split out for testability
/// without allocating hundreds of MiB).
fn check_entry_size(name: &str, size: u64, limit: u64) -> Result<(), ArchiveError> {
    if size > limit {
        return Err(ArchiveError::EntryTooLarge {
            name: name.to_string(),
            limit,
        });
    }
    Ok(())
}

/// Serializes and writes a backup archive, enforcing the original's
/// format validation and size limits before writing anything.
pub fn write_backup_archive(input: &BackupArchiveInput<'_>) -> Result<Vec<u8>, ArchiveError> {
    validate_manifest(input.manifest)?;
    if let Some(settings) = input.settings {
        validate_portable_settings(settings)?;
    }

    let manifest_json = serde_json::to_string(input.manifest)
        .map_err(|e| ArchiveError::InvalidZip(format!("manifest serialization: {e}")))?;
    let settings_json = input
        .settings
        .map(serde_json::to_string)
        .transpose()
        .map_err(|e| ArchiveError::InvalidZip(format!("settings serialization: {e}")))?;

    check_entry_size(
        BACKUP_MANIFEST_ENTRY,
        manifest_json.len() as u64,
        limits::MANIFEST_BYTES,
    )?;
    check_entry_size(
        BACKUP_DATABASE_ENTRY,
        input.database.len() as u64,
        limits::DATABASE_BYTES,
    )?;
    if let Some(json) = &settings_json {
        check_entry_size(
            BACKUP_SETTINGS_ENTRY,
            json.len() as u64,
            limits::SETTINGS_BYTES,
        )?;
    }
    let total = manifest_json.len() as u64
        + input.database.len() as u64
        + settings_json.as_deref().map_or(0, |s| s.len() as u64);
    if total > limits::TOTAL_BYTES {
        return Err(ArchiveError::TotalTooLarge { total });
    }

    let cursor = std::io::Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(cursor);
    let options =
        FileOptions::<'static, ()>::DEFAULT.compression_method(CompressionMethod::Deflated);

    writer
        .start_file(BACKUP_MANIFEST_ENTRY, options)
        .map_err(|e| ArchiveError::InvalidZip(e.to_string()))?;
    writer
        .write_all(manifest_json.as_bytes())
        .map_err(|e| ArchiveError::Io(e.to_string()))?;

    if let Some(json) = &settings_json {
        writer
            .start_file(BACKUP_SETTINGS_ENTRY, options)
            .map_err(|e| ArchiveError::InvalidZip(e.to_string()))?;
        writer
            .write_all(json.as_bytes())
            .map_err(|e| ArchiveError::Io(e.to_string()))?;
    }

    writer
        .start_file(BACKUP_DATABASE_ENTRY, options)
        .map_err(|e| ArchiveError::InvalidZip(e.to_string()))?;
    writer
        .write_all(input.database)
        .map_err(|e| ArchiveError::Io(e.to_string()))?;

    let cursor = writer
        .finish()
        .map_err(|e| ArchiveError::InvalidZip(e.to_string()))?;
    Ok(cursor.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::read_backup_archive;
    use crate::manifest::{BackupPlatform, PortableSetting, SettingType};

    fn sample_manifest() -> BackupManifest {
        BackupManifest {
            format_version: 2,
            platform: BackupPlatform::Desktop,
            database_version: Some(73),
        }
    }

    fn sample_settings() -> PortableSettings {
        PortableSettings {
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
            ],
        }
    }

    #[test]
    fn write_then_read_roundtrip_preserves_everything() {
        let settings = sample_settings();
        let database = b"SQLite format 3\0roundtrip-db-content";
        let bytes = write_backup_archive(&BackupArchiveInput {
            manifest: &sample_manifest(),
            settings: Some(&settings),
            database,
        })
        .expect("write");

        let archive = read_backup_archive(&bytes).expect("read back");
        assert_eq!(archive.manifest, sample_manifest());
        assert_eq!(archive.settings.as_ref(), Some(&settings));
        assert_eq!(archive.database, database);
        assert!(!archive.legacy_settings_present);
    }

    #[test]
    fn writes_legacy_style_archive_without_settings() {
        let database = b"legacy-db";
        let bytes = write_backup_archive(&BackupArchiveInput {
            manifest: &sample_manifest(),
            settings: None,
            database,
        })
        .expect("write");
        let archive = read_backup_archive(&bytes).expect("read back");
        assert!(archive.settings.is_none());
        assert_eq!(archive.database, database);
    }

    #[test]
    fn rejects_invalid_manifest_before_writing() {
        let manifest = BackupManifest {
            format_version: 99,
            platform: BackupPlatform::Desktop,
            database_version: Some(73),
        };
        let result = write_backup_archive(&BackupArchiveInput {
            manifest: &manifest,
            settings: None,
            database: b"db",
        });
        assert!(matches!(
            result,
            Err(ArchiveError::Manifest(
                crate::manifest::BackupFormatError::UnsupportedManifestVersion { found: 99 }
            ))
        ));
    }

    #[test]
    fn rejects_non_restorable_database_version() {
        let manifest = BackupManifest {
            format_version: 2,
            platform: BackupPlatform::Desktop,
            database_version: Some(74),
        };
        let result = write_backup_archive(&BackupArchiveInput {
            manifest: &manifest,
            settings: None,
            database: b"db",
        });
        assert!(matches!(result, Err(ArchiveError::Manifest(_))));
    }

    #[test]
    fn rejects_invalid_settings_before_writing() {
        let settings = PortableSettings {
            format_version: 99,
            entries: vec![],
        };
        let result = write_backup_archive(&BackupArchiveInput {
            manifest: &sample_manifest(),
            settings: Some(&settings),
            database: b"db",
        });
        assert!(matches!(result, Err(ArchiveError::Manifest(_))));
    }

    #[test]
    fn entry_size_check_enforces_limits() {
        assert!(
            check_entry_size("song.db", limits::DATABASE_BYTES, limits::DATABASE_BYTES).is_ok()
        );
        assert!(matches!(
            check_entry_size("song.db", limits::DATABASE_BYTES + 1, limits::DATABASE_BYTES),
            Err(ArchiveError::EntryTooLarge { name, limit }) if name == "song.db" && limit == limits::DATABASE_BYTES
        ));
        assert!(matches!(
            check_entry_size(
                "backup.json",
                limits::MANIFEST_BYTES + 1,
                limits::MANIFEST_BYTES
            ),
            Err(ArchiveError::EntryTooLarge { .. })
        ));
    }
}
