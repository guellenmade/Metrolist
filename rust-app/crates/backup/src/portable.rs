//! Applying portable settings backups to a settings store.
//!
//! Mirrors the original's restore path (`applyBatch(entries, removedKeys)`
//! in `DesktopFileSettings` / `restoreBackupSettingsSnapshot`): entries from
//! `settings.json` are applied to the store, `removedKeys` are deleted, and
//! secret keys are partitioned out for routing to the platform secret store.

use std::collections::HashSet;

use metrolist_settings::{AppliedBatch, SettingEntry, SettingsStore};

use crate::manifest::{validate_portable_settings, BackupFormatError, PortableSettings};

/// Applies a portable settings payload to `store`.
///
/// The payload is re-validated defensively before application. Secret keys
/// are not written to the public store; they are returned in
/// [`AppliedBatch::secret_entries`].
pub fn apply_portable_settings(
    store: &mut SettingsStore,
    settings: &PortableSettings,
    removed_keys: &HashSet<String>,
    secret_keys: &HashSet<String>,
) -> Result<AppliedBatch, BackupFormatError> {
    validate_portable_settings(settings)?;
    let entries: Vec<SettingEntry> = settings
        .entries
        .iter()
        .map(|e| SettingEntry {
            key: e.key.clone(),
            value: e.value.clone(),
        })
        .collect();
    Ok(store.apply_batch(&entries, removed_keys, secret_keys))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::parse_portable_settings;
    use metrolist_settings::{AppPaths, BaseDirs};
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_app_paths(test: &str) -> AppPaths {
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "metrolist-portable-test-{}-{test}-{unique}",
            std::process::id()
        ));
        let base = BaseDirs {
            config_home: root.join("config"),
            state_home: root.join("state"),
            data_home: root.join("data"),
            cache_home: root.join("cache"),
        };
        AppPaths::from_base(&base)
    }

    /// Migration fixture test: an existing user settings file plus a backup
    /// payload are merged without data loss.
    #[test]
    fn restore_backup_into_existing_settings_without_data_loss() {
        let paths = temp_app_paths("restore");
        fs::create_dir_all(paths.settings_file.parent().unwrap()).unwrap();
        // Existing user file (authored fixture, no real user data): a legacy
        // key that must survive, a key the backup overwrites, a key the
        // backup removes, and a value with characters that need escaping.
        let existing = "\
# existing user settings (authored fixture)\n\
themeMode=LIGHT\n\
legacyKey=must-survive\n\
removeMe=gone\n\
artistNameAliases=Sigur R\\u00f3s= sigur ros\n";
        fs::write(&paths.settings_file, existing).unwrap();

        // Backup payload (authored fixture in the original's JSON shape).
        let backup_json = r#"{
            "formatVersion": 1,
            "entries": [
                {"key": "themeMode", "type": "STRING", "value": "DARK"},
                {"key": "pureBlack", "type": "BOOLEAN", "value": "true"},
                {"key": "cacheSizeMb", "type": "INT", "value": "512"},
                {"key": "lastSync", "type": "LONG", "value": "1735689600000"},
                {"key": "lyricsTextSize", "type": "FLOAT", "value": "1.5"},
                {"key": "newKey", "type": "STRING", "value": "neu mit ÄÜÖ"},
                {"key": "innerTubeCookie", "type": "STRING", "value": "top-secret"}
            ]
        }"#;

        let blob_keys: HashSet<String> = HashSet::new();
        let mut store = metrolist_settings::SettingsStore::load(&paths, blob_keys).expect("load");
        assert_eq!(store.get_string("themeMode"), Some("LIGHT"));

        let backup = parse_portable_settings(backup_json).expect("valid backup");
        let removed: HashSet<String> = ["removeMe".to_string()].into_iter().collect();
        let secrets: HashSet<String> = ["innerTubeCookie".to_string()].into_iter().collect();
        let result =
            apply_portable_settings(&mut store, &backup, &removed, &secrets).expect("apply");
        assert_eq!(result.applied, 6); // 7 entries minus 1 secret
        assert_eq!(result.removed, 1);
        assert_eq!(result.secret_entries.len(), 1);
        assert_eq!(result.secret_entries[0].value, "top-secret");

        store.save(&paths).expect("save");
        let reloaded =
            metrolist_settings::SettingsStore::load(&paths, HashSet::new()).expect("reload");

        // Overwritten and new values are present with correct types.
        assert_eq!(reloaded.get_string("themeMode"), Some("DARK"));
        assert_eq!(reloaded.get_bool("pureBlack"), Some(true));
        assert_eq!(reloaded.get_i32("cacheSizeMb"), Some(512));
        assert_eq!(reloaded.get_i64("lastSync"), Some(1_735_689_600_000));
        assert_eq!(reloaded.get_f64("lyricsTextSize"), Some(1.5));
        assert_eq!(reloaded.get_string("newKey"), Some("neu mit ÄÜÖ"));
        // No data loss: untouched legacy keys survive, removed keys are gone.
        assert_eq!(reloaded.get_string("legacyKey"), Some("must-survive"));
        assert_eq!(reloaded.get_string("removeMe"), None);
        assert_eq!(
            reloaded.get_string("artistNameAliases"),
            Some("Sigur Rós= sigur ros")
        );
        // Secrets never land in the public store or on disk.
        assert_eq!(reloaded.get_string("innerTubeCookie"), None);
        let raw = fs::read_to_string(&paths.settings_file).expect("read back");
        assert!(!raw.contains("top-secret"));

        // The persisted file round-trips through the properties codec.
        let reparsed = metrolist_settings::load(&raw);
        assert_eq!(reparsed, *reloaded.public_entries());

        let _ = fs::remove_dir_all(paths.settings_file.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn invalid_backup_is_rejected_before_touching_the_store() {
        let mut store = SettingsStore::new(HashSet::new());
        store.set_string("keepKey", "keep");
        let invalid = PortableSettings {
            format_version: 99,
            entries: vec![],
        };
        let result =
            apply_portable_settings(&mut store, &invalid, &HashSet::new(), &HashSet::new());
        assert!(matches!(
            result,
            Err(BackupFormatError::UnsupportedPortableSettingsVersion { found: 99 })
        ));
        assert_eq!(store.get_string("keepKey"), Some("keep"));
    }
}
