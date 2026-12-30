//! Typed settings store over `settings.properties`, compatible with the
//! original's `DesktopFileSettings` (`PlatformSettings.desktop.kt`).
//!
//! Original semantics ported here:
//! * **Everything is stored as a string** (`putString(key, value.toString())`).
//! * Typed getters are **lenient**: `getInt(key, default)` parses the stored
//!   string and falls back to `defaultValue` when parsing fails
//!   (`toIntOrNull() ?: defaultValue`). Strict variants returning `Option`
//!   are provided additionally.
//! * **Blob keys** (the original's `largeSettingKeys`/`blobFiles`) are stored
//!   as separate UTF-8 text files under `settings-blobs/<key>` instead of in
//!   `settings.properties`.
//! * Writes are **atomic** (temporary file + rename), like the original's
//!   `flushPublic`.
//! * [`SettingsStore::apply_batch`] mirrors `applyBatch(entries, removedKeys)`
//!   of the backup-restore path. Secret keys are *partitioned out* into the
//!   returned [`AppliedBatch::secret_entries`] so the caller can route them
//!   to the platform secret store (DPAPI/libsecret) — that store is not part
//!   of this crate yet.
//!
//! Known, documented deviation: [`format_java_float`] matches Java's
//! `Float.toString`/`Double.toString` for the value ranges that occur in
//! settings (roughly 1e-3..1e7); outside that range Java switches to
//! scientific notation (`1.0E-4`) while this implementation keeps plain
//! decimal notation. Parsing is unaffected (both notations parse).

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::paths::AppPaths;
use crate::properties::{self, Properties};

/// One typed setting entry as exchanged with the backup format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingEntry {
    pub key: String,
    pub value: String,
}

/// Result of [`SettingsStore::apply_batch`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppliedBatch {
    /// Number of public entries applied.
    pub applied: usize,
    /// Number of keys removed.
    pub removed: usize,
    /// Entries whose keys are secret keys; the caller must route them to the
    /// platform secret store (not yet implemented in this crate).
    pub secret_entries: Vec<SettingEntry>,
}

/// In-memory settings store with optional blob-key routing.
#[derive(Debug, Clone, Default)]
pub struct SettingsStore {
    values: Properties,
    blobs: BTreeMap<String, String>,
    blob_keys: HashSet<String>,
}

impl SettingsStore {
    /// Creates an empty store; `blob_keys` are routed to blob files.
    pub fn new(blob_keys: HashSet<String>) -> Self {
        Self {
            values: Properties::new(),
            blobs: BTreeMap::new(),
            blob_keys,
        }
    }

    /// Loads a store from an app config directory (`settings.properties` plus
    /// `settings-blobs/` for the given blob keys). Missing files are not an
    /// error and yield an empty store.
    pub fn load(app_paths: &AppPaths, blob_keys: HashSet<String>) -> io::Result<Self> {
        let mut store = Self::new(blob_keys);
        if app_paths.settings_file.exists() {
            let content = fs::read_to_string(&app_paths.settings_file)?;
            store.values = properties::load(&content);
        }
        for key in store.blob_keys.clone() {
            let path = app_paths.settings_blobs_dir.join(&key);
            if path.exists() {
                let content = fs::read_to_string(&path)?;
                // A blob file shadows a same-named properties entry, like the
                // original's getStringOrNull (blob file wins when it exists).
                store.values.remove(&key);
                store.blobs.insert(key, content);
            }
        }
        Ok(store)
    }

    /// All public (non-blob) key/value pairs.
    pub fn public_entries(&self) -> &Properties {
        &self.values
    }

    /// Raw string value of a public key.
    pub fn get_string(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Lenient string getter with default (original `getString`).
    pub fn get_string_or<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.get_string(key).unwrap_or(default)
    }

    /// Strict boolean parse: only `true`/`false` (lowercase) are valid.
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        match self.get_string(key)? {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }

    /// Lenient boolean getter with default (original semantics).
    pub fn get_bool_or(&self, key: &str, default: bool) -> bool {
        self.get_bool(key).unwrap_or(default)
    }

    pub fn get_i32(&self, key: &str) -> Option<i32> {
        self.get_string(key)?.parse().ok()
    }

    pub fn get_i32_or(&self, key: &str, default: i32) -> i32 {
        self.get_i32(key).unwrap_or(default)
    }

    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get_string(key)?.parse().ok()
    }

    pub fn get_i64_or(&self, key: &str, default: i64) -> i64 {
        self.get_i64(key).unwrap_or(default)
    }

    pub fn get_f64(&self, key: &str) -> Option<f64> {
        self.get_string(key)?.parse().ok()
    }

    pub fn get_f64_or(&self, key: &str, default: f64) -> f64 {
        self.get_f64(key).unwrap_or(default)
    }

    /// Blob value of a blob key.
    pub fn get_blob(&self, key: &str) -> Option<&str> {
        self.blobs.get(key).map(String::as_str)
    }

    pub fn set_string(&mut self, key: &str, value: &str) {
        if self.blob_keys.contains(key) {
            self.values.remove(key);
            self.blobs.insert(key.to_string(), value.to_string());
        } else {
            self.blobs.remove(key);
            self.values.insert(key.to_string(), value.to_string());
        }
    }

    pub fn set_bool(&mut self, key: &str, value: bool) {
        self.set_string(key, if value { "true" } else { "false" });
    }

    pub fn set_i32(&mut self, key: &str, value: i32) {
        self.set_string(key, &value.to_string());
    }

    pub fn set_i64(&mut self, key: &str, value: i64) {
        self.set_string(key, &value.to_string());
    }

    /// Stores a float using Java-like formatting (see module docs).
    pub fn set_f64(&mut self, key: &str, value: f64) {
        self.set_string(key, &format_java_float(value));
    }

    pub fn remove(&mut self, key: &str) -> bool {
        let a = self.values.remove(key).is_some();
        let b = self.blobs.remove(key).is_some();
        a || b
    }

    /// Applies a batch of entries and removals like the original's
    /// `applyBatch`. Secret keys are not applied here; they are returned in
    /// [`AppliedBatch::secret_entries`] for the caller to route to the
    /// platform secret store.
    pub fn apply_batch(
        &mut self,
        entries: &[SettingEntry],
        removed_keys: &HashSet<String>,
        secret_keys: &HashSet<String>,
    ) -> AppliedBatch {
        let mut result = AppliedBatch::default();
        for key in removed_keys {
            if secret_keys.contains(key) {
                continue; // secret removals are routed by the caller
            }
            if self.remove(key) {
                result.removed += 1;
            }
        }
        for entry in entries {
            if secret_keys.contains(&entry.key) {
                result.secret_entries.push(entry.clone());
                continue;
            }
            self.set_string(&entry.key, &entry.value);
            result.applied += 1;
        }
        result
    }

    /// Atomically persists the store into the app config directory:
    /// `settings.properties` plus one file per blob key under
    /// `settings-blobs/`. Blob files of keys that are no longer blobs are
    /// removed.
    pub fn save(&self, app_paths: &AppPaths) -> io::Result<()> {
        if let Some(parent) = app_paths.settings_file.parent() {
            fs::create_dir_all(parent)?;
        }
        write_atomic(
            &app_paths.settings_file,
            properties::store(&self.values).as_bytes(),
        )?;

        fs::create_dir_all(&app_paths.settings_blobs_dir)?;
        for (key, content) in &self.blobs {
            let path = app_paths.settings_blobs_dir.join(key);
            write_atomic(&path, content.as_bytes())?;
        }
        // Remove stale blob files that are no longer blob keys.
        if let Ok(entries) = fs::read_dir(&app_paths.settings_blobs_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if !self.blob_keys.contains(name.as_ref())
                    && !self.blobs.contains_key(name.as_ref())
                {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        Ok(())
    }
}

/// Writes `content` to `path` atomically via a sibling temporary file and
/// rename (same directory, so the rename is atomic on POSIX and Windows).
fn write_atomic(path: &Path, content: &[u8]) -> io::Result<()> {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "settings".to_string());
    let tmp_path: PathBuf = path.with_file_name(format!("{file_name}.tmp"));
    fs::write(&tmp_path, content)?;
    fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Formats a float like Java's `Float.toString`/`Double.toString` for the
/// value ranges occurring in settings. See module docs for the documented
/// deviation outside ~1e-3..1e7.
pub fn format_java_float(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if value == value.trunc() && value.abs() < 1e7 {
        // Integral values: Java always prints a trailing ".0".
        return format!("{value:.1}");
    }
    let s = format!("{value}");
    if !s.contains('.') && !s.contains('e') && !s.contains("inf") && !s.contains("NaN") {
        format!("{s}.0")
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_app_paths(test: &str) -> AppPaths {
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "metrolist-settings-test-{}-{test}-{unique}",
            std::process::id()
        ));
        let base = crate::paths::BaseDirs {
            config_home: root.join("config"),
            state_home: root.join("state"),
            data_home: root.join("data"),
            cache_home: root.join("cache"),
        };
        AppPaths::from_base(&base)
    }

    fn cleanup(paths: &AppPaths) {
        if let Some(root) = paths.settings_file.parent().and_then(|p| p.parent()) {
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn lenient_getters_fall_back_to_default_on_corrupt_values() {
        let mut store = SettingsStore::new(HashSet::new());
        store.set_string("badInt", "abc");
        store.set_string("badBool", "yes");
        store.set_i32("goodInt", 42);
        assert_eq!(store.get_i32_or("badInt", 7), 7);
        assert_eq!(store.get_i32("badInt"), None);
        assert!(store.get_bool_or("badBool", true));
        assert_eq!(store.get_bool("badBool"), None);
        assert_eq!(store.get_i32_or("goodInt", 0), 42);
        assert_eq!(store.get_string_or("missing", "fallback"), "fallback");
        assert_eq!(store.get_i64_or("missing", 99), 99);
        assert_eq!(store.get_f64_or("missing", 1.5), 1.5);
    }

    #[test]
    fn strict_bool_parse_accepts_only_true_false() {
        let mut store = SettingsStore::new(HashSet::new());
        store.set_bool("a", true);
        store.set_bool("b", false);
        assert_eq!(store.get_bool("a"), Some(true));
        assert_eq!(store.get_bool("b"), Some(false));
        store.set_string("c", "True");
        assert_eq!(store.get_bool("c"), None);
    }

    #[test]
    fn java_float_formatting() {
        assert_eq!(format_java_float(1.0), "1.0");
        assert_eq!(format_java_float(-3.0), "-3.0");
        assert_eq!(format_java_float(1.5), "1.5");
        assert_eq!(format_java_float(0.85), "0.85");
        assert_eq!(format_java_float(0.0), "0.0");
        assert_eq!(format_java_float(f64::NAN), "NaN");
        assert_eq!(format_java_float(f64::INFINITY), "Infinity");
        assert_eq!(format_java_float(f64::NEG_INFINITY), "-Infinity");
    }

    #[test]
    fn save_and_load_roundtrip_preserves_everything() {
        let paths = temp_app_paths("roundtrip");
        let blob_keys: HashSet<String> = ["likedSongsJson".to_string()].into_iter().collect();
        let mut store = SettingsStore::new(blob_keys.clone());
        store.set_string("themeMode", "DARK");
        store.set_bool("pureBlack", true);
        store.set_i32("cacheSizeMb", 512);
        store.set_i64("lastSync", 1_735_689_600_000);
        store.set_f64("lyricsTextSize", 1.5);
        store.set_string("artistNameAliases", "Björk= bjork, BJÖRK");
        store.set_string("likedSongsJson", "[{\"id\":\"abc\"}]");
        store.save(&paths).expect("save");

        // No temporary files may be left behind (atomic write).
        assert!(!paths
            .settings_file
            .with_file_name("settings.properties.tmp")
            .exists());

        let loaded = SettingsStore::load(&paths, blob_keys).expect("load");
        assert_eq!(loaded.get_string("themeMode"), Some("DARK"));
        assert_eq!(loaded.get_bool("pureBlack"), Some(true));
        assert_eq!(loaded.get_i32("cacheSizeMb"), Some(512));
        assert_eq!(loaded.get_i64("lastSync"), Some(1_735_689_600_000));
        assert_eq!(loaded.get_f64("lyricsTextSize"), Some(1.5));
        assert_eq!(
            loaded.get_string("artistNameAliases"),
            Some("Björk= bjork, BJÖRK")
        );
        assert_eq!(
            loaded.get_blob("likedSongsJson"),
            Some("[{\"id\":\"abc\"}]")
        );
        // Blob keys must not appear in the properties file.
        let raw = fs::read_to_string(&paths.settings_file).expect("read properties");
        assert!(!raw.contains("likedSongsJson"));
        assert!(paths.settings_blobs_dir.join("likedSongsJson").exists());
        cleanup(&paths);
    }

    #[test]
    fn blob_file_shadows_properties_entry_on_load() {
        let paths = temp_app_paths("shadow");
        fs::create_dir_all(paths.settings_file.parent().unwrap()).unwrap();
        fs::create_dir_all(&paths.settings_blobs_dir).unwrap();
        fs::write(&paths.settings_file, "bigKey=inline\n").unwrap();
        fs::write(paths.settings_blobs_dir.join("bigKey"), "from-blob").unwrap();
        let blob_keys: HashSet<String> = ["bigKey".to_string()].into_iter().collect();
        let store = SettingsStore::load(&paths, blob_keys).expect("load");
        assert_eq!(store.get_blob("bigKey"), Some("from-blob"));
        assert_eq!(store.get_string("bigKey"), None);
        cleanup(&paths);
    }

    #[test]
    fn apply_batch_applies_removes_and_partitions_secrets() {
        let mut store = SettingsStore::new(HashSet::new());
        store.set_string("legacyKey", "old");
        store.set_string("keepKey", "keep");
        let entries = vec![
            SettingEntry {
                key: "themeMode".to_string(),
                value: "DARK".to_string(),
            },
            SettingEntry {
                key: "innerTubeCookie".to_string(),
                value: "secret".to_string(),
            },
        ];
        let removed: HashSet<String> = ["legacyKey".to_string()].into_iter().collect();
        let secrets: HashSet<String> = ["innerTubeCookie".to_string()].into_iter().collect();
        let result = store.apply_batch(&entries, &removed, &secrets);
        assert_eq!(result.applied, 1);
        assert_eq!(result.removed, 1);
        assert_eq!(result.secret_entries.len(), 1);
        assert_eq!(result.secret_entries[0].key, "innerTubeCookie");
        assert_eq!(store.get_string("themeMode"), Some("DARK"));
        assert_eq!(store.get_string("legacyKey"), None);
        assert_eq!(store.get_string("keepKey"), Some("keep"));
        // Secret values must never land in the public store.
        assert_eq!(store.get_string("innerTubeCookie"), None);
    }

    #[test]
    fn save_removes_stale_blob_files() {
        let paths = temp_app_paths("stale");
        let blob_keys: HashSet<String> = ["a".to_string(), "b".to_string()].into_iter().collect();
        let mut store = SettingsStore::new(blob_keys.clone());
        store.set_string("a", "1");
        store.set_string("b", "2");
        store.save(&paths).expect("save");
        assert!(paths.settings_blobs_dir.join("a").exists());
        assert!(paths.settings_blobs_dir.join("b").exists());
        // Remove key "b" from the blob key set and re-save.
        let smaller: HashSet<String> = ["a".to_string()].into_iter().collect();
        let mut store2 = SettingsStore::new(smaller);
        store2.set_string("a", "1");
        store2.save(&paths).expect("save2");
        assert!(paths.settings_blobs_dir.join("a").exists());
        assert!(!paths.settings_blobs_dir.join("b").exists());
        cleanup(&paths);
    }
}

impl SettingsStore {
    /// Applies a batch using the ported secret-key registry
    /// ([`crate::keys::secret_settings_keys`]) for secret routing — the
    /// convenience wrapper matching the original's built-in key knowledge.
    pub fn apply_batch_with_registry(
        &mut self,
        entries: &[SettingEntry],
        removed_keys: &std::collections::HashSet<String>,
    ) -> AppliedBatch {
        self.apply_batch(entries, removed_keys, crate::keys::secret_settings_keys())
    }
}

#[cfg(test)]
mod registry_tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn registry_routes_known_secret_keys_automatically() {
        let mut store = SettingsStore::new(HashSet::new());
        let entries = vec![
            SettingEntry {
                key: "themeMode".to_string(),
                value: "DARK".to_string(),
            },
            SettingEntry {
                key: "lastFmSession".to_string(),
                value: "session-secret".to_string(),
            },
            SettingEntry {
                key: "spotifySession".to_string(),
                value: "spotify-secret".to_string(),
            },
        ];
        let result = store.apply_batch_with_registry(&entries, &HashSet::new());
        assert_eq!(result.applied, 1);
        assert_eq!(result.secret_entries.len(), 2);
        assert_eq!(store.get_string("themeMode"), Some("DARK"));
        assert_eq!(store.get_string("lastFmSession"), None);
        assert_eq!(store.get_string("spotifySession"), None);
    }
}
