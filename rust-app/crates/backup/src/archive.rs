//! ZIP container reading for backups with the original's size limits.
//!
//! The original backup is an unencrypted ZIP (`DesktopBackupRestoreManager`,
//! `BackupArchiveLimits`) with the entries `backup.json`, `settings.json`
//! (format version 2) or `settings.preferences_pb` (legacy version 1) and
//! `song.db`. This module reads such archives into memory while enforcing
//! the documented limits:
//!
//! * at most 16 entries, 600 MiB total (sum of uncompressed entry sizes;
//!   the input itself must also not exceed 600 MiB),
//! * per-entry limits: manifest 64 KiB, settings 10 MiB, database 512 MiB,
//!   unknown entries 10 MiB,
//! * duplicate entry names are rejected. This is enforced by scanning the
//!   raw central directory ourselves: the `zip` crate collapses duplicate
//!   names into its internal name-keyed map at construction time, which
//!   would make duplicates (and the true entry count for the limit check)
//!   invisible to iteration,
//! * manifest and database entries are required; `settings.json` is
//!   optional but must parse when present.
//!
//! Deviations from the original that are deliberate and documented here:
//! the total limit is applied to the sum of uncompressed sizes (the
//! original streams entries and applies per-entry limits), and the legacy
//! `settings.preferences_pb` entry is capped at the settings limit
//! (10 MiB) — its protobuf parsing is not yet ported.

use std::collections::HashSet;
use std::error::Error;
use std::fmt;
use std::io::{Cursor, Read};

use zip::ZipArchive;

use crate::manifest::{
    limits, parse_manifest, parse_portable_settings, BackupFormatError, BackupManifest,
    PortableSettings, BACKUP_DATABASE_ENTRY, BACKUP_MANIFEST_ENTRY, BACKUP_SETTINGS_ENTRY,
    LEGACY_SETTINGS_ENTRY,
};

/// A fully read and validated backup archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupArchive {
    pub manifest: BackupManifest,
    /// Parsed `settings.json`; `None` for legacy version 1 archives.
    pub settings: Option<PortableSettings>,
    /// Whether the legacy `settings.preferences_pb` entry is present
    /// (its protobuf content is not yet parsed).
    pub legacy_settings_present: bool,
    /// Raw bytes of the legacy `settings.preferences_pb` entry when
    /// present; decode with [`crate::legacy_prefs::decode_legacy_preferences`].
    pub legacy_settings: Option<Vec<u8>>,
    /// Raw bytes of the `song.db` entry.
    pub database: Vec<u8>,
}

/// Archive reading/validation failures.
#[derive(Debug)]
pub enum ArchiveError {
    InvalidZip(String),
    TooManyEntries { found: usize },
    EntryTooLarge { name: String, limit: u64 },
    TotalTooLarge { total: u64 },
    DuplicateEntry { name: String },
    MissingEntry { name: &'static str },
    Manifest(BackupFormatError),
    Io(String),
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidZip(message) => write!(f, "invalid ZIP archive: {message}"),
            Self::TooManyEntries { found } => {
                write!(
                    f,
                    "archive has {found} entries, limit is {}",
                    limits::MAX_ENTRIES
                )
            }
            Self::EntryTooLarge { name, limit } => {
                write!(f, "entry '{name}' exceeds its size limit of {limit} bytes")
            }
            Self::TotalTooLarge { total } => {
                write!(
                    f,
                    "archive content totals {total} bytes, limit is {}",
                    limits::TOTAL_BYTES
                )
            }
            Self::DuplicateEntry { name } => write!(f, "duplicate entry '{name}'"),
            Self::MissingEntry { name } => write!(f, "required entry '{name}' is missing"),
            Self::Manifest(error) => write!(f, "{error}"),
            Self::Io(message) => write!(f, "I/O error while reading archive: {message}"),
        }
    }
}

impl Error for ArchiveError {}

impl From<BackupFormatError> for ArchiveError {
    fn from(error: BackupFormatError) -> Self {
        Self::Manifest(error)
    }
}

/// Reads and validates a backup archive from its raw bytes.
pub fn read_backup_archive(bytes: &[u8]) -> Result<BackupArchive, ArchiveError> {
    if bytes.len() as u64 > limits::TOTAL_BYTES {
        return Err(ArchiveError::TotalTooLarge {
            total: bytes.len() as u64,
        });
    }
    // Raw central directory scan: authoritative entry count and duplicate
    // detection (the `zip` crate collapses duplicate names internally).
    let raw_names = scan_central_directory_names(bytes)?;
    if raw_names.len() > limits::MAX_ENTRIES {
        return Err(ArchiveError::TooManyEntries {
            found: raw_names.len(),
        });
    }
    let mut unique = HashSet::new();
    for name in &raw_names {
        if !unique.insert(name.clone()) {
            return Err(ArchiveError::DuplicateEntry {
                name: String::from_utf8_lossy(name).into_owned(),
            });
        }
    }

    let cursor = Cursor::new(bytes);
    let mut archive =
        ZipArchive::new(cursor).map_err(|e| ArchiveError::InvalidZip(e.to_string()))?;
    if archive.len() > limits::MAX_ENTRIES {
        return Err(ArchiveError::TooManyEntries {
            found: archive.len(),
        });
    }

    let mut seen = HashSet::new();
    let mut manifest: Option<BackupManifest> = None;
    let mut settings: Option<PortableSettings> = None;
    let mut legacy_settings_present = false;
    let mut legacy_settings: Option<Vec<u8>> = None;
    let mut database: Option<Vec<u8>> = None;
    let mut total: u64 = 0;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| ArchiveError::InvalidZip(e.to_string()))?;
        let name = entry.name().to_string();
        if !seen.insert(name.clone()) {
            return Err(ArchiveError::DuplicateEntry { name });
        }
        let size = entry.size();
        total = total.saturating_add(size);
        if total > limits::TOTAL_BYTES {
            return Err(ArchiveError::TotalTooLarge { total });
        }
        let limit = match name.as_str() {
            BACKUP_MANIFEST_ENTRY => limits::MANIFEST_BYTES,
            BACKUP_SETTINGS_ENTRY | LEGACY_SETTINGS_ENTRY => limits::SETTINGS_BYTES,
            BACKUP_DATABASE_ENTRY => limits::DATABASE_BYTES,
            _ => limits::UNKNOWN_ENTRY_BYTES,
        };
        if size > limit {
            return Err(ArchiveError::EntryTooLarge { name, limit });
        }

        match name.as_str() {
            BACKUP_MANIFEST_ENTRY => {
                let content = read_entry(&mut entry, limit)?;
                let text = String::from_utf8(content)
                    .map_err(|e| ArchiveError::Manifest(BackupFormatError::Json(e.to_string())))?;
                manifest = Some(parse_manifest(&text)?);
            }
            BACKUP_SETTINGS_ENTRY => {
                let content = read_entry(&mut entry, limit)?;
                let text = String::from_utf8(content)
                    .map_err(|e| ArchiveError::Manifest(BackupFormatError::Json(e.to_string())))?;
                settings = Some(parse_portable_settings(&text)?);
            }
            LEGACY_SETTINGS_ENTRY => {
                legacy_settings_present = true;
                legacy_settings = Some(read_entry(&mut entry, limit)?);
            }
            BACKUP_DATABASE_ENTRY => {
                database = Some(read_entry(&mut entry, limit)?);
            }
            _ => {
                // Unknown entry: size already validated, content skipped.
            }
        }
    }

    let manifest = manifest.ok_or(ArchiveError::MissingEntry {
        name: BACKUP_MANIFEST_ENTRY,
    })?;
    let database = database.ok_or(ArchiveError::MissingEntry {
        name: BACKUP_DATABASE_ENTRY,
    })?;
    Ok(BackupArchive {
        manifest,
        settings,
        legacy_settings_present,
        legacy_settings,
        database,
    })
}

/// Scans the raw central directory and returns the entry names in order.
///
/// Implemented manually because the `zip` crate collapses duplicate names
/// into a name-keyed map at construction time, which would hide both
/// duplicates and the true entry count. ZIP64 archives are out of scope
/// here: the archive limits (600 MiB total) are far below the ZIP64
/// thresholds, so a classic EOCD record is expected.
fn scan_central_directory_names(bytes: &[u8]) -> Result<Vec<Vec<u8>>, ArchiveError> {
    const EOCD_SIG: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
    const CENTRAL_SIG: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
    const EOCD_LEN: usize = 22;
    const CENTRAL_FIXED_LEN: usize = 46;
    // EOCD can be followed by a comment of up to 65535 bytes.
    let search_start = bytes.len().saturating_sub(EOCD_LEN + 65_535);
    if bytes.len() < EOCD_LEN {
        return Err(ArchiveError::InvalidZip("too short for EOCD".to_string()));
    }
    let mut eocd_pos = None;
    for pos in (search_start..=bytes.len() - EOCD_LEN).rev() {
        if bytes[pos..pos + 4] == EOCD_SIG {
            eocd_pos = Some(pos);
            break;
        }
    }
    let eocd = eocd_pos.ok_or_else(|| ArchiveError::InvalidZip("EOCD not found".to_string()))?;
    let read_u16 = |pos: usize| -> Result<u16, ArchiveError> {
        let slice = bytes
            .get(pos..pos + 2)
            .ok_or_else(|| ArchiveError::InvalidZip("truncated record".to_string()))?;
        Ok(u16::from_le_bytes([slice[0], slice[1]]))
    };
    let read_u32 = |pos: usize| -> Result<u32, ArchiveError> {
        let slice = bytes
            .get(pos..pos + 4)
            .ok_or_else(|| ArchiveError::InvalidZip("truncated record".to_string()))?;
        Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
    };
    let entry_count = read_u16(eocd + 10)? as usize;
    let cd_offset = read_u32(eocd + 16)? as usize;

    let mut names = Vec::with_capacity(entry_count);
    let mut pos = cd_offset;
    for _ in 0..entry_count {
        let sig = bytes
            .get(pos..pos + 4)
            .ok_or_else(|| ArchiveError::InvalidZip("truncated central directory".to_string()))?;
        if sig != CENTRAL_SIG {
            return Err(ArchiveError::InvalidZip(
                "bad central directory signature".to_string(),
            ));
        }
        let name_len = read_u16(pos + 28)? as usize;
        let extra_len = read_u16(pos + 30)? as usize;
        let comment_len = read_u16(pos + 32)? as usize;
        let name_start = pos + CENTRAL_FIXED_LEN;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or_else(|| ArchiveError::InvalidZip("name length overflow".to_string()))?;
        let name = bytes
            .get(name_start..name_end)
            .ok_or_else(|| ArchiveError::InvalidZip("truncated entry name".to_string()))?;
        names.push(name.to_vec());
        pos = name_end
            .checked_add(extra_len)
            .and_then(|p| p.checked_add(comment_len))
            .ok_or_else(|| ArchiveError::InvalidZip("record length overflow".to_string()))?;
    }
    Ok(names)
}

/// Reads one entry fully, defensively capped at `limit` bytes.
fn read_entry<R: Read>(entry: &mut R, limit: u64) -> Result<Vec<u8>, ArchiveError> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let read = entry
            .read(&mut chunk)
            .map_err(|e| ArchiveError::Io(e.to_string()))?;
        if read == 0 {
            break;
        }
        if buffer.len() as u64 + read as u64 > limit {
            return Err(ArchiveError::EntryTooLarge {
                name: "<stream>".to_string(),
                limit,
            });
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::SettingType;
    use std::io::Write;
    use zip::write::FileOptions;
    use zip::ZipWriter;

    fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let cursor = Cursor::new(Vec::new());
        let mut writer = ZipWriter::new(cursor);
        for (name, content) in entries {
            writer
                .start_file(*name, FileOptions::<'static, ()>::DEFAULT)
                .expect("start file");
            writer.write_all(content).expect("write entry");
        }
        writer.finish().expect("finish zip").into_inner()
    }

    fn valid_manifest_json() -> &'static str {
        r#"{"formatVersion":2,"platform":"DESKTOP","databaseVersion":73}"#
    }

    fn valid_settings_json() -> &'static str {
        r#"{"formatVersion":1,"entries":[{"key":"themeMode","type":"STRING","value":"DARK"}]}"#
    }

    #[test]
    fn reads_valid_v2_archive() {
        let bytes = build_zip(&[
            (BACKUP_MANIFEST_ENTRY, valid_manifest_json().as_bytes()),
            (BACKUP_SETTINGS_ENTRY, valid_settings_json().as_bytes()),
            (BACKUP_DATABASE_ENTRY, b"SQLite format 3\0fake-db"),
        ]);
        let archive = read_backup_archive(&bytes).expect("valid archive");
        assert_eq!(archive.manifest.format_version, 2);
        assert_eq!(archive.manifest.database_version, Some(73));
        let settings = archive.settings.expect("settings present");
        assert_eq!(settings.entries[0].key, "themeMode");
        assert_eq!(settings.entries[0].setting_type, SettingType::String);
        assert_eq!(archive.database, b"SQLite format 3\0fake-db");
        assert!(!archive.legacy_settings_present);
    }

    #[test]
    fn reads_legacy_v1_archive_with_protobuf_settings_entry() {
        let bytes = build_zip(&[
            (
                BACKUP_MANIFEST_ENTRY,
                r#"{"formatVersion":1,"platform":"ANDROID","databaseVersion":1}"#.as_bytes(),
            ),
            (LEGACY_SETTINGS_ENTRY, b"\x08\x01fake-protobuf"),
            (BACKUP_DATABASE_ENTRY, b"legacy-db"),
        ]);
        let archive = read_backup_archive(&bytes).expect("valid legacy archive");
        assert_eq!(archive.manifest.format_version, 1);
        assert!(archive.legacy_settings_present);
        assert_eq!(
            archive.legacy_settings.as_deref(),
            Some(b"\x08\x01fake-protobuf".as_slice())
        );
        assert!(archive.settings.is_none());
        assert_eq!(archive.database, b"legacy-db");
    }

    #[test]
    fn rejects_missing_manifest() {
        let bytes = build_zip(&[(BACKUP_DATABASE_ENTRY, b"db")]);
        assert!(matches!(
            read_backup_archive(&bytes),
            Err(ArchiveError::MissingEntry {
                name: BACKUP_MANIFEST_ENTRY
            })
        ));
    }

    #[test]
    fn rejects_missing_database() {
        let bytes = build_zip(&[(BACKUP_MANIFEST_ENTRY, valid_manifest_json().as_bytes())]);
        assert!(matches!(
            read_backup_archive(&bytes),
            Err(ArchiveError::MissingEntry {
                name: BACKUP_DATABASE_ENTRY
            })
        ));
    }

    #[test]
    fn rejects_too_many_entries() {
        let mut entries: Vec<(&str, &[u8])> = vec![
            (BACKUP_MANIFEST_ENTRY, valid_manifest_json().as_bytes()),
            (BACKUP_DATABASE_ENTRY, b"db"),
        ];
        let names: Vec<String> = (0..15).map(|i| format!("extra-{i}.txt")).collect();
        for name in &names {
            entries.push((name.as_str(), b"x"));
        }
        let bytes = build_zip(&entries);
        assert!(matches!(
            read_backup_archive(&bytes),
            Err(ArchiveError::TooManyEntries { found: 17 })
        ));
    }

    #[test]
    fn rejects_oversized_manifest() {
        let big = vec![b'a'; (limits::MANIFEST_BYTES + 1) as usize];
        let bytes = build_zip(&[
            (BACKUP_MANIFEST_ENTRY, big.as_slice()),
            (BACKUP_DATABASE_ENTRY, b"db"),
        ]);
        assert!(matches!(
            read_backup_archive(&bytes),
            Err(ArchiveError::EntryTooLarge { name, .. }) if name == BACKUP_MANIFEST_ENTRY
        ));
    }

    #[test]
    fn rejects_oversized_unknown_entry() {
        let big = vec![b'a'; (limits::UNKNOWN_ENTRY_BYTES + 1) as usize];
        let bytes = build_zip(&[
            (BACKUP_MANIFEST_ENTRY, valid_manifest_json().as_bytes()),
            (BACKUP_DATABASE_ENTRY, b"db"),
            ("unknown.bin", big.as_slice()),
        ]);
        assert!(matches!(
            read_backup_archive(&bytes),
            Err(ArchiveError::EntryTooLarge { name, .. }) if name == "unknown.bin"
        ));
    }

    #[test]
    fn tolerates_unknown_entry_within_limit() {
        let bytes = build_zip(&[
            (BACKUP_MANIFEST_ENTRY, valid_manifest_json().as_bytes()),
            (BACKUP_DATABASE_ENTRY, b"db"),
            ("notes.txt", b"hello"),
        ]);
        assert!(read_backup_archive(&bytes).is_ok());
    }

    #[test]
    fn rejects_duplicate_entries() {
        // The ZipWriter refuses duplicate names itself, so build with a
        // same-length placeholder name and patch the name bytes afterwards.
        // ZIP stores names in plain text in local headers and the central
        // directory; the CRC covers only file data, so the archive stays
        // valid.
        let bytes = build_zip(&[
            (BACKUP_MANIFEST_ENTRY, valid_manifest_json().as_bytes()),
            ("backup.js0n", valid_manifest_json().as_bytes()),
            (BACKUP_DATABASE_ENTRY, b"db"),
        ]);
        let bytes = replace_bytes(&bytes, b"backup.js0n", b"backup.json");
        let result = read_backup_archive(&bytes);
        assert!(matches!(
            result,
            Err(ArchiveError::DuplicateEntry { name }) if name == BACKUP_MANIFEST_ENTRY
        ));
    }

    /// Replaces all occurrences of `from` with `to`; both must have the
    /// same length.
    fn replace_bytes(haystack: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
        assert_eq!(from.len(), to.len());
        let mut out = Vec::with_capacity(haystack.len());
        let mut i = 0;
        while i < haystack.len() {
            if haystack[i..].starts_with(from) {
                out.extend_from_slice(to);
                i += from.len();
            } else {
                out.push(haystack[i]);
                i += 1;
            }
        }
        out
    }

    #[test]
    fn rejects_invalid_manifest_json() {
        let bytes = build_zip(&[
            (BACKUP_MANIFEST_ENTRY, b"not json"),
            (BACKUP_DATABASE_ENTRY, b"db"),
        ]);
        assert!(matches!(
            read_backup_archive(&bytes),
            Err(ArchiveError::Manifest(_))
        ));
    }

    #[test]
    fn rejects_non_restorable_database_version_in_manifest() {
        let bytes = build_zip(&[
            (
                BACKUP_MANIFEST_ENTRY,
                r#"{"formatVersion":2,"platform":"DESKTOP","databaseVersion":74}"#.as_bytes(),
            ),
            (BACKUP_DATABASE_ENTRY, b"db"),
        ]);
        assert!(matches!(
            read_backup_archive(&bytes),
            Err(ArchiveError::Manifest(
                BackupFormatError::UnsupportedDatabaseVersion { found: 74 }
            ))
        ));
    }

    #[test]
    fn rejects_non_zip_input() {
        assert!(matches!(
            read_backup_archive(b"this is not a zip file"),
            Err(ArchiveError::InvalidZip(_))
        ));
    }
}
