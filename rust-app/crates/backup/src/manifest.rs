//! Backup format models and validation compatible with the Kotlin original.
//!
//! The original backup is an unencrypted ZIP archive with the entries
//! `backup.json` ([`BackupManifest`], `CURRENT_FORMAT_VERSION = 2`),
//! `song.db` (SQLite snapshot) and `settings.json` ([`PortableSettings`],
//! format version 1). This module implements the JSON models and their
//! validation; ZIP container reading with the original's size limits
//! ([`limits`]) is planned as a separate module.
//!
//! Field names and enum spellings follow kotlinx.serialization defaults
//! of the original (`formatVersion`, `platform` as `ANDROID`/`DESKTOP`/
//! `IOS`, `SettingType` as `STRING`/`BOOLEAN`/`INT`/`LONG`/`FLOAT`).

use std::error::Error;
use std::fmt;

use serde::{Deserialize, Serialize};

use metrolist_db::require_supported_backup_database_version;

/// Current backup manifest format version of the original.
pub const CURRENT_FORMAT_VERSION: u32 = 2;
/// Format version of the portable settings payload.
pub const PORTABLE_SETTINGS_FORMAT_VERSION: u32 = 1;

/// Entry names inside the backup ZIP archive.
pub const BACKUP_MANIFEST_ENTRY: &str = "backup.json";
pub const BACKUP_SETTINGS_ENTRY: &str = "settings.json";
pub const BACKUP_DATABASE_ENTRY: &str = "song.db";
/// Legacy settings entry of format version 1 backups (hand-written
/// protobuf in the original; parsing is not yet ported).
pub const LEGACY_SETTINGS_ENTRY: &str = "settings.preferences_pb";

/// Size limits of the original (`BackupArchiveLimits`).
pub mod limits {
    /// Maximum size of the database entry.
    pub const DATABASE_BYTES: u64 = 512 * 1024 * 1024;
    /// Maximum size of the settings entry.
    pub const SETTINGS_BYTES: u64 = 10 * 1024 * 1024;
    /// Maximum size of the manifest entry.
    pub const MANIFEST_BYTES: u64 = 64 * 1024;
    /// Maximum size of any unknown entry.
    pub const UNKNOWN_ENTRY_BYTES: u64 = 10 * 1024 * 1024;
    /// Maximum number of entries in the archive.
    pub const MAX_ENTRIES: usize = 16;
    /// Maximum total size of the archive.
    pub const TOTAL_BYTES: u64 = 600 * 1024 * 1024;
}

/// Platform that created a backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BackupPlatform {
    Android,
    Desktop,
    Ios,
}

/// Contents of `backup.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupManifest {
    #[serde(rename = "formatVersion")]
    pub format_version: u32,
    pub platform: BackupPlatform,
    #[serde(rename = "databaseVersion", default)]
    pub database_version: Option<u32>,
}

/// Setting value types of the original (`SettingType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SettingType {
    String,
    Boolean,
    Int,
    Long,
    Float,
}

/// One entry of the portable settings payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortableSetting {
    pub key: String,
    #[serde(rename = "type")]
    pub setting_type: SettingType,
    pub value: String,
}

/// Contents of `settings.json` (`PortableSettings`, format version 1).
///
/// Note: like in the original, credential keys can be included in clear
/// text — backups must be stored accordingly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortableSettings {
    #[serde(rename = "formatVersion")]
    pub format_version: u32,
    #[serde(default)]
    pub entries: Vec<PortableSetting>,
}

/// Backup format validation failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupFormatError {
    /// Manifest format version is not supported.
    UnsupportedManifestVersion { found: u32 },
    /// Portable settings format version is not supported.
    UnsupportedPortableSettingsVersion { found: u32 },
    /// A portable settings entry has an empty key.
    EmptyKey { index: usize },
    /// A portable settings value does not parse as its declared type.
    InvalidValue { key: String, expected: &'static str },
    /// The manifest's database version is not restorable.
    UnsupportedDatabaseVersion { found: u32 },
    /// JSON parsing/serialization failure.
    Json(String),
}

impl fmt::Display for BackupFormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedManifestVersion { found } => {
                write!(f, "unsupported backup manifest format version {found}")
            }
            Self::UnsupportedPortableSettingsVersion { found } => {
                write!(f, "unsupported portable settings format version {found}")
            }
            Self::EmptyKey { index } => {
                write!(f, "portable settings entry {index} has an empty key")
            }
            Self::InvalidValue { key, expected } => {
                write!(f, "value of setting '{key}' is not a valid {expected}")
            }
            Self::UnsupportedDatabaseVersion { found } => {
                write!(f, "backup database version {found} is not supported")
            }
            Self::Json(message) => write!(f, "invalid backup JSON: {message}"),
        }
    }
}

impl Error for BackupFormatError {}

impl From<serde_json::Error> for BackupFormatError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error.to_string())
    }
}

/// Parses and validates a `backup.json` manifest.
pub fn parse_manifest(json: &str) -> Result<BackupManifest, BackupFormatError> {
    let manifest: BackupManifest = serde_json::from_str(json)?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

/// Validates a manifest: supported format version and, when present, a
/// restorable database version (delegates to the db crate's version gate).
pub fn validate_manifest(manifest: &BackupManifest) -> Result<(), BackupFormatError> {
    if manifest.format_version == 0 || manifest.format_version > CURRENT_FORMAT_VERSION {
        return Err(BackupFormatError::UnsupportedManifestVersion {
            found: manifest.format_version,
        });
    }
    if let Some(version) = manifest.database_version {
        require_supported_backup_database_version(version)
            .map_err(|_| BackupFormatError::UnsupportedDatabaseVersion { found: version })?;
    }
    Ok(())
}

/// Parses and validates a `settings.json` portable settings payload.
pub fn parse_portable_settings(json: &str) -> Result<PortableSettings, BackupFormatError> {
    let settings: PortableSettings = serde_json::from_str(json)?;
    validate_portable_settings(&settings)?;
    Ok(settings)
}

/// Validates portable settings: format version 1, non-empty keys and
/// values that parse as their declared [`SettingType`].
pub fn validate_portable_settings(settings: &PortableSettings) -> Result<(), BackupFormatError> {
    if settings.format_version != PORTABLE_SETTINGS_FORMAT_VERSION {
        return Err(BackupFormatError::UnsupportedPortableSettingsVersion {
            found: settings.format_version,
        });
    }
    for (index, entry) in settings.entries.iter().enumerate() {
        if entry.key.is_empty() {
            return Err(BackupFormatError::EmptyKey { index });
        }
        let valid = match entry.setting_type {
            SettingType::String => true,
            SettingType::Boolean => matches!(entry.value.as_str(), "true" | "false"),
            SettingType::Int => entry.value.parse::<i32>().is_ok(),
            SettingType::Long => entry.value.parse::<i64>().is_ok(),
            SettingType::Float => entry.value.parse::<f64>().is_ok(),
        };
        if !valid {
            return Err(BackupFormatError::InvalidValue {
                key: entry.key.clone(),
                expected: match entry.setting_type {
                    SettingType::String => "string",
                    SettingType::Boolean => "boolean",
                    SettingType::Int => "int",
                    SettingType::Long => "long",
                    SettingType::Float => "float",
                },
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_desktop_manifest_v2() {
        let json = r#"{"formatVersion":2,"platform":"DESKTOP","databaseVersion":73}"#;
        let manifest = parse_manifest(json).expect("valid manifest");
        assert_eq!(manifest.format_version, 2);
        assert_eq!(manifest.platform, BackupPlatform::Desktop);
        assert_eq!(manifest.database_version, Some(73));
    }

    #[test]
    fn parses_manifest_with_null_database_version() {
        let json = r#"{"formatVersion":2,"platform":"ANDROID","databaseVersion":null}"#;
        let manifest = parse_manifest(json).expect("valid manifest");
        assert_eq!(manifest.platform, BackupPlatform::Android);
        assert_eq!(manifest.database_version, None);
    }

    #[test]
    fn rejects_unknown_platform() {
        let json = r#"{"formatVersion":2,"platform":"WINDOWS","databaseVersion":73}"#;
        assert!(matches!(
            parse_manifest(json),
            Err(BackupFormatError::Json(_))
        ));
    }

    #[test]
    fn validates_manifest_format_versions() {
        for version in [1, 2] {
            let manifest = BackupManifest {
                format_version: version,
                platform: BackupPlatform::Desktop,
                database_version: Some(73),
            };
            assert!(validate_manifest(&manifest).is_ok(), "version {version}");
        }
        for version in [0, 3, 99] {
            let manifest = BackupManifest {
                format_version: version,
                platform: BackupPlatform::Desktop,
                database_version: Some(73),
            };
            assert_eq!(
                validate_manifest(&manifest),
                Err(BackupFormatError::UnsupportedManifestVersion { found: version })
            );
        }
    }

    #[test]
    fn manifest_rejects_non_restorable_database_version() {
        let manifest = BackupManifest {
            format_version: 2,
            platform: BackupPlatform::Desktop,
            database_version: Some(74),
        };
        assert_eq!(
            validate_manifest(&manifest),
            Err(BackupFormatError::UnsupportedDatabaseVersion { found: 74 })
        );
        // Legacy version 1 and 36..=73 remain restorable.
        for version in [1, 36, 73] {
            let manifest = BackupManifest {
                format_version: 2,
                platform: BackupPlatform::Desktop,
                database_version: Some(version),
            };
            assert!(validate_manifest(&manifest).is_ok(), "version {version}");
        }
    }

    #[test]
    fn parses_and_validates_portable_settings() {
        let json = r#"{
            "formatVersion": 1,
            "entries": [
                {"key": "themeMode", "type": "STRING", "value": "DARK"},
                {"key": "pureBlack", "type": "BOOLEAN", "value": "true"},
                {"key": "lyricsTextSize", "type": "FLOAT", "value": "1.5"},
                {"key": "cacheSizeMb", "type": "INT", "value": "512"},
                {"key": "lastSync", "type": "LONG", "value": "1735689600000"}
            ]
        }"#;
        let settings = parse_portable_settings(json).expect("valid settings");
        assert_eq!(settings.entries.len(), 5);
        assert_eq!(settings.entries[0].setting_type, SettingType::String);
        assert_eq!(settings.entries[1].setting_type, SettingType::Boolean);
    }

    #[test]
    fn portable_settings_roundtrip() {
        let settings = PortableSettings {
            format_version: 1,
            entries: vec![PortableSetting {
                key: "themeMode".to_string(),
                setting_type: SettingType::String,
                value: "DARK".to_string(),
            }],
        };
        let json = serde_json::to_string(&settings).expect("serialize");
        let parsed = parse_portable_settings(&json).expect("parse back");
        assert_eq!(parsed, settings);
    }

    #[test]
    fn rejects_wrong_portable_settings_version() {
        let settings = PortableSettings {
            format_version: 2,
            entries: vec![],
        };
        assert_eq!(
            validate_portable_settings(&settings),
            Err(BackupFormatError::UnsupportedPortableSettingsVersion { found: 2 })
        );
    }

    #[test]
    fn rejects_empty_key() {
        let settings = PortableSettings {
            format_version: 1,
            entries: vec![PortableSetting {
                key: String::new(),
                setting_type: SettingType::String,
                value: "x".to_string(),
            }],
        };
        assert_eq!(
            validate_portable_settings(&settings),
            Err(BackupFormatError::EmptyKey { index: 0 })
        );
    }

    #[test]
    fn rejects_values_that_do_not_parse_as_declared_type() {
        for (setting_type, value, expected) in [
            (SettingType::Boolean, "yes", "boolean"),
            (SettingType::Int, "1.5", "int"),
            (SettingType::Int, "99999999999", "int"),
            (SettingType::Long, "abc", "long"),
            (SettingType::Float, "abc", "float"),
        ] {
            let settings = PortableSettings {
                format_version: 1,
                entries: vec![PortableSetting {
                    key: "k".to_string(),
                    setting_type,
                    value: value.to_string(),
                }],
            };
            assert_eq!(
                validate_portable_settings(&settings),
                Err(BackupFormatError::InvalidValue {
                    key: "k".to_string(),
                    expected
                }),
                "{setting_type:?} {value}"
            );
        }
    }

    #[test]
    fn rejects_unknown_setting_type_at_parse() {
        let json = r#"{"formatVersion":1,"entries":[{"key":"k","type":"BLOB","value":"x"}]}"#;
        assert!(matches!(
            parse_portable_settings(json),
            Err(BackupFormatError::Json(_))
        ));
    }
}
