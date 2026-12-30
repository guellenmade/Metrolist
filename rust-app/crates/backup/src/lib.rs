//! Backup/restore/import crate.
//!
//! Contract scope (see `ARCHITECTURE.md`): reading and writing the backup
//! format of the Kotlin original (fixture-tested against
//! `desktopApp/src/jvmTest/resources/backup`), plus playlist imports
//! (Spotify, Deezer, Tidal, Amazon Music, CSV). Migrations must be lossless.
//!
//! Currently implemented and tested:
//! * [`manifest`]: `backup.json` ([`BackupManifest`]) and `settings.json`
//!   ([`PortableSettings`]) models with validation compatible with the
//!   original (format versions, platform enum, setting types, database
//!   version gate via `metrolist-db`).
//! * [`archive`]: ZIP container reading with the original's size limits
//!   ([`manifest::limits`]), required-entry checks and legacy
//!   `settings.preferences_pb` detection.
//! * [`portable`]: applying `settings.json` payloads to a
//!   `metrolist-settings` store (restore path), including the
//!   no-data-loss migration fixture test.
//! * [`writer`]: writing backup ZIP archives with format validation and
//!   the original's size limits; round-trip tested against [`archive`].
//! * [`legacy_prefs`]: decoder for the legacy `settings.preferences_pb`
//!   entry (format version 1 backups), ported from `LegacyPreferencesProto.kt`.
//! * [`validate`]: restore-time validation of the archived database
//!   (version gate, integrity/foreign-key checks, trigger whitelist).

pub mod archive;
pub mod export;
pub mod legacy_convert;
pub mod legacy_prefs;
pub mod manifest;
pub mod portable;
pub mod validate;
pub mod writer;

pub use archive::{read_backup_archive, ArchiveError, BackupArchive};
pub use export::{export_portable_settings, TypeResolver};
pub use legacy_convert::{
    apply_legacy_data_migrations, copy_legacy_tables, legacy_data_migrations,
    require_supported_backup_database_tables, LegacyConvertError,
};
pub use legacy_prefs::{decode_legacy_preferences, LegacyPrefsError, LegacyValue};
pub use portable::apply_portable_settings;
pub use validate::{
    validate_backup_archive, validate_restored_database, BackupValidationReport,
    RestoreValidationError, RestoredDatabaseReport,
};
pub use writer::{write_backup_archive, BackupArchiveInput};

pub use manifest::{
    parse_manifest, parse_portable_settings, validate_manifest, validate_portable_settings,
    BackupFormatError, BackupManifest, BackupPlatform, PortableSetting, PortableSettings,
    SettingType, BACKUP_DATABASE_ENTRY, BACKUP_MANIFEST_ENTRY, BACKUP_SETTINGS_ENTRY,
    CURRENT_FORMAT_VERSION, LEGACY_SETTINGS_ENTRY, PORTABLE_SETTINGS_FORMAT_VERSION,
};
