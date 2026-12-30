//! Export of settings as a portable settings payload (the counterpart of
//! [`crate::portable::apply_portable_settings`]), completing the settings
//! backup round-trip: store → export → write archive → read → apply.
//!
//! The original's `exportBackupSettings()` knows each key's `SettingType`
//! from its `settingTypes` registry. This crate does not have the full
//! type registry yet, so the export takes a **type resolver** callback:
//! keys the resolver knows get their declared type, everything else is
//! exported as `STRING` (lossless, since all values are stored as
//! strings anyway). Secret keys are excluded from the export, matching
//! the original's `backupExcludedKeys` behavior for non-portable keys —
//! note the original *does* export credential keys when they are in its
//! `backupCredentialKeys` list; that list is not ported yet, so this
//! implementation excludes all secret keys (the safer default, documented
//! as a deviation).

use metrolist_settings::{secret_settings_keys, SettingsStore};

use crate::manifest::{
    PortableSetting, PortableSettings, SettingType, PORTABLE_SETTINGS_FORMAT_VERSION,
};

/// Resolves the setting type of a key; `None` means "export as STRING".
pub type TypeResolver<'a> = dyn Fn(&str) -> Option<SettingType> + 'a;

/// Exports the public entries of a store as a [`PortableSettings`]
/// payload (format version 1), excluding secret keys.
pub fn export_portable_settings(
    store: &SettingsStore,
    resolve_type: &TypeResolver<'_>,
) -> PortableSettings {
    let secrets = secret_settings_keys();
    let entries = store
        .public_entries()
        .iter()
        .filter(|(key, _)| !secrets.contains(*key))
        .map(|(key, value)| PortableSetting {
            key: key.clone(),
            setting_type: resolve_type(key).unwrap_or(SettingType::String),
            value: value.clone(),
        })
        .collect();
    PortableSettings {
        format_version: PORTABLE_SETTINGS_FORMAT_VERSION,
        entries,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::parse_portable_settings;
    use crate::portable::apply_portable_settings;
    use std::collections::HashSet;

    #[test]
    fn export_excludes_secrets_and_resolves_types() {
        let mut store = SettingsStore::new(HashSet::new());
        store.set_string("themeMode", "DARK");
        store.set_bool("pureBlack", true);
        store.set_i32("cacheSizeMb", 512);
        store.set_string("innerTubeCookie", "secret-cookie");

        let exported = export_portable_settings(&store, &|key| match key {
            "pureBlack" => Some(SettingType::Boolean),
            "cacheSizeMb" => Some(SettingType::Int),
            _ => None,
        });
        assert_eq!(exported.format_version, 1);
        assert_eq!(exported.entries.len(), 3);
        let by_key = |k: &str| exported.entries.iter().find(|e| e.key == k);
        assert_eq!(
            by_key("themeMode").unwrap().setting_type,
            SettingType::String
        );
        assert_eq!(
            by_key("pureBlack").unwrap().setting_type,
            SettingType::Boolean
        );
        assert_eq!(by_key("pureBlack").unwrap().value, "true");
        assert_eq!(
            by_key("cacheSizeMb").unwrap().setting_type,
            SettingType::Int
        );
        assert!(
            by_key("innerTubeCookie").is_none(),
            "secret must not export"
        );
    }

    #[test]
    fn export_write_read_apply_roundtrip_preserves_values() {
        // Source store with typed values.
        let mut source = SettingsStore::new(HashSet::new());
        source.set_string("themeMode", "DARK");
        source.set_bool("pureBlack", true);
        source.set_i32("cacheSizeMb", 512);
        source.set_i64("lastSync", 1_735_689_600_000);
        source.set_f64("lyricsTextSize", 1.5);
        source.set_string("artistNameAliases", "Björk= bjork");

        // Export → serialize → parse (the JSON wire form) → apply to a
        // fresh store.
        let exported = export_portable_settings(&source, &|key| match key {
            "pureBlack" => Some(SettingType::Boolean),
            "cacheSizeMb" => Some(SettingType::Int),
            "lastSync" => Some(SettingType::Long),
            "lyricsTextSize" => Some(SettingType::Float),
            _ => None,
        });
        let json = serde_json::to_string(&exported).expect("serialize");
        let parsed = parse_portable_settings(&json).expect("parse back");

        let mut target = SettingsStore::new(HashSet::new());
        let result =
            apply_portable_settings(&mut target, &parsed, &HashSet::new(), &HashSet::new())
                .expect("apply");
        assert_eq!(result.applied, 6);

        // Every value survives the round-trip with its type.
        assert_eq!(target.get_string("themeMode"), Some("DARK"));
        assert_eq!(target.get_bool("pureBlack"), Some(true));
        assert_eq!(target.get_i32("cacheSizeMb"), Some(512));
        assert_eq!(target.get_i64("lastSync"), Some(1_735_689_600_000));
        assert_eq!(target.get_f64("lyricsTextSize"), Some(1.5));
        assert_eq!(target.get_string("artistNameAliases"), Some("Björk= bjork"));
        assert_eq!(target.public_entries(), source.public_entries());
    }
}
