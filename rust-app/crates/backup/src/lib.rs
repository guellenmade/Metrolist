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

pub mod manifest;

pub use manifest::{
    parse_manifest, parse_portable_settings, validate_manifest, validate_portable_settings,
    BackupFormatError, BackupManifest, BackupPlatform, PortableSetting, PortableSettings,
    SettingType, BACKUP_DATABASE_ENTRY, BACKUP_MANIFEST_ENTRY, BACKUP_SETTINGS_ENTRY,
    CURRENT_FORMAT_VERSION, LEGACY_SETTINGS_ENTRY, PORTABLE_SETTINGS_FORMAT_VERSION,
};
