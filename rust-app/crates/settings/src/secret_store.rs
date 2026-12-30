//! Secret store contract plus a file-backed fallback store, ported from the
//! Kotlin original (`PlatformSettings.desktop.kt`).
//!
//! The original routes every secret setting key (the original's
//! `secureSettingsKeys`, see `crate::keys::SECRET_SETTING_KEYS`) through an
//! internal `SecretStore` interface with platform implementations:
//! `WindowsEncryptedSecretStore` (`DPAPI`), `LinuxSecretServiceStore`
//! (Secret Service/`libsecret`), `MacOsKeychainSecretStore` (Keychain) and
//! `UnavailableSecretStore`, an owner-only plaintext file fallback used when
//! the platform store is unavailable.
//!
//! This module ports that contract as the [`SecretStore`] trait and provides
//! two implementations:
//!
//! * [`FileSecretStore`] — the file-backed fallback, mirroring the
//!   original's `UnavailableSecretStore`: secrets live in a
//!   `java.util.Properties` file (read/written via [`crate::properties`], so
//!   existing `secrets.properties` files stay readable without data loss),
//!   writes are atomic (temporary file + rename, like the original's
//!   `atomicStore`) and the file is restricted to owner read/write (`0600`
//!   on Unix, like the original's `restrictToOwner`). **This is the fallback
//!   only**: `DPAPI` (Windows) and `libsecret` (Linux) will land as their own
//!   [`SecretStore`] implementations later.
//! * [`MemorySecretStore`] — in-memory store for tests and callers without
//!   persistence needs.
//!
//! Mapping of the original interface to [`SecretStore`]:
//!
//! * `get(key): String?` → [`SecretStore::get`]
//! * `put(key, value)` → [`SecretStore::put`]
//! * `remove(key)` → [`SecretStore::remove`] (additionally reports whether
//!   the key existed)
//! * `hasKey(key)` → [`SecretStore::contains`]
//! * `keys(): Set<String>` → [`SecretStore::keys`] (sorted `Vec<String>`)
//! * `flush()` → [`SecretStore::flush`]
//! * `clear()` and `asMutableMap()` are not part of the trait: clearing is
//!   expressed by removing all [`SecretStore::keys`], and mutable-map access
//!   is replaced by `put`/`remove` (Rust ownership).
//!
//! Documented deviations from the original:
//!
//! * [`FileSecretStore::open`] returns an error for an unreadable existing
//!   file; the original's `readProperties` preserves such files as backups
//!   and continues with an empty store. Recovery/backup policy is left to
//!   the caller here.
//! * Only the secrets *file* is restricted to `0600`; the original also
//!   restricts the application directories to `0700`, which belongs to
//!   directory setup (see `crate::paths`), not to the store.
//! * [`SecretStore::flush`] always rewrites the file, like the original's
//!   `UnavailableSecretStore.flush`.

use std::error::Error;
use std::fmt;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::properties::{self, Properties};

/// Counter for unique temporary file names within this process.
static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Failure of a [`SecretStore`] operation.
///
/// Carries a context message plus the underlying I/O error, mirroring the
/// original's `IOException`/`IllegalStateException` failures of the desktop
/// secret stores.
#[derive(Debug)]
pub struct SecretStoreError {
    message: String,
    source: Option<io::Error>,
}

impl SecretStoreError {
    /// Creates an error with a plain message and no underlying cause.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            source: None,
        }
    }

    /// Creates an error with a context message and the underlying I/O error.
    pub fn io(message: impl Into<String>, source: io::Error) -> Self {
        Self {
            message: message.into(),
            source: Some(source),
        }
    }
}

impl fmt::Display for SecretStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.source {
            Some(source) => write!(f, "{} ({source})", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl Error for SecretStoreError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.source.as_ref().map(|source| source as &dyn Error)
    }
}

impl From<io::Error> for SecretStoreError {
    fn from(error: io::Error) -> Self {
        Self::io("secret store I/O error", error)
    }
}

/// Contract of a secret store, ported from the original's internal
/// `SecretStore` interface (`PlatformSettings.desktop.kt`).
///
/// All secret setting keys must be routed through this trait so they never
/// land in the public `settings.properties`. The trait is object safe, so
/// callers can use `Box<dyn SecretStore>` for the platform store selected at
/// startup. Values are plain strings; implementations may buffer changes in
/// memory, and [`SecretStore::flush`] makes them durable.
pub trait SecretStore {
    /// Returns the value of `key`, or `None` when the key is absent
    /// (original `get(key): String?`).
    ///
    /// # Errors
    ///
    /// Returns [`SecretStoreError`] when the underlying store fails.
    fn get(&self, key: &str) -> Result<Option<String>, SecretStoreError>;

    /// Stores `value` under `key`, overwriting any previous value (original
    /// `put(key, value)`). The change is durable after
    /// [`SecretStore::flush`].
    ///
    /// # Errors
    ///
    /// Returns [`SecretStoreError`] when the underlying store fails.
    fn put(&mut self, key: &str, value: &str) -> Result<(), SecretStoreError>;

    /// Removes `key` and returns whether it existed (original `remove(key)`,
    /// which returns `Unit`). The change is durable after
    /// [`SecretStore::flush`].
    ///
    /// # Errors
    ///
    /// Returns [`SecretStoreError`] when the underlying store fails.
    fn remove(&mut self, key: &str) -> Result<bool, SecretStoreError>;

    /// Returns whether `key` exists (original `hasKey(key)`).
    ///
    /// # Errors
    ///
    /// Returns [`SecretStoreError`] when the underlying store fails.
    fn contains(&self, key: &str) -> Result<bool, SecretStoreError>;

    /// Returns all stored keys, sorted ascending (original
    /// `keys(): Set<String>`).
    ///
    /// # Errors
    ///
    /// Returns [`SecretStoreError`] when the underlying store fails.
    fn keys(&self) -> Result<Vec<String>, SecretStoreError>;

    /// Makes all previous [`SecretStore::put`]/[`SecretStore::remove`]
    /// changes durable (original `flush()`).
    ///
    /// # Errors
    ///
    /// Returns [`SecretStoreError`] when the changes cannot be persisted.
    fn flush(&mut self) -> Result<(), SecretStoreError>;
}

/// File-backed fallback secret store, mirroring the original's
/// `UnavailableSecretStore` (`PlatformSettings.desktop.kt`).
///
/// Secrets are kept in a `java.util.Properties` file (parsed/serialized with
/// [`crate::properties::load`]/[`crate::properties::store`], so existing
/// `secrets.properties` files remain readable without data loss). Writes are
/// atomic (temporary file in the same directory + rename, like the
/// original's `atomicStore`/`atomicWrite`) and the file is restricted to
/// owner read/write (`0600` on Unix, like the original's `restrictToOwner`)
/// — both when created and on every [`SecretStore::flush`].
///
/// **This is the fallback store.** The platform stores — `DPAPI` on Windows
/// and `libsecret`/Secret Service on Linux — will be added as their own
/// [`SecretStore`] implementations later; the file store remains the
/// fallback for platforms without a secure store and for portable mode.
///
/// The file content is loaded into memory at [`FileSecretStore::open`] and
/// kept there; external changes to the file while the store is open are not
/// picked up (same as the original, which loads its `Properties` once).
#[derive(Debug)]
pub struct FileSecretStore {
    path: PathBuf,
    values: Properties,
}

impl FileSecretStore {
    /// Opens the store at `path`.
    ///
    /// Creates the parent directory and the file when they are missing (the
    /// file directly with owner-only `0600` rights, like the original's
    /// `ensureFileExists`); an existing file is tightened to `0600` as well.
    /// A missing or empty file yields an empty store, an existing file is
    /// parsed with [`crate::properties::load`].
    ///
    /// # Errors
    ///
    /// Returns [`SecretStoreError`] when the directory or file cannot be
    /// created or an existing file cannot be read. Unlike the original's
    /// `readProperties` (which preserves unreadable files as backups and
    /// starts empty), the caller decides about recovery here.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, SecretStoreError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|error| {
                    SecretStoreError::io(
                        format!("cannot create secrets directory {}", parent.display()),
                        error,
                    )
                })?;
            }
        }
        let values = if path.exists() {
            let content = fs::read_to_string(&path).map_err(|error| {
                SecretStoreError::io(
                    format!("cannot read secrets file {}", path.display()),
                    error,
                )
            })?;
            properties::load(&content)
        } else {
            create_owner_only_file(&path).map_err(|error| {
                SecretStoreError::io(
                    format!("cannot create secrets file {}", path.display()),
                    error,
                )
            })?;
            Properties::new()
        };
        restrict_to_owner(&path).map_err(|error| {
            SecretStoreError::io(
                format!("cannot restrict {} to owner-only access", path.display()),
                error,
            )
        })?;
        Ok(Self { path, values })
    }

    /// The file this store persists to on [`SecretStore::flush`].
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl SecretStore for FileSecretStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretStoreError> {
        Ok(self.values.get(key).cloned())
    }

    fn put(&mut self, key: &str, value: &str) -> Result<(), SecretStoreError> {
        self.values.insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn remove(&mut self, key: &str) -> Result<bool, SecretStoreError> {
        Ok(self.values.remove(key).is_some())
    }

    fn contains(&self, key: &str) -> Result<bool, SecretStoreError> {
        Ok(self.values.contains_key(key))
    }

    fn keys(&self) -> Result<Vec<String>, SecretStoreError> {
        Ok(self.values.keys().cloned().collect())
    }

    fn flush(&mut self) -> Result<(), SecretStoreError> {
        write_atomic(&self.path, &properties::store(&self.values))
    }
}

/// In-memory [`SecretStore`] for tests and callers without persistence
/// needs. [`SecretStore::flush`] is a no-op; nothing ever leaves the
/// process.
#[derive(Debug, Clone, Default)]
pub struct MemorySecretStore {
    values: Properties,
}

impl MemorySecretStore {
    /// Creates an empty in-memory store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for MemorySecretStore {
    fn get(&self, key: &str) -> Result<Option<String>, SecretStoreError> {
        Ok(self.values.get(key).cloned())
    }

    fn put(&mut self, key: &str, value: &str) -> Result<(), SecretStoreError> {
        self.values.insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn remove(&mut self, key: &str) -> Result<bool, SecretStoreError> {
        Ok(self.values.remove(key).is_some())
    }

    fn contains(&self, key: &str) -> Result<bool, SecretStoreError> {
        Ok(self.values.contains_key(key))
    }

    fn keys(&self) -> Result<Vec<String>, SecretStoreError> {
        Ok(self.values.keys().cloned().collect())
    }

    fn flush(&mut self) -> Result<(), SecretStoreError> {
        Ok(())
    }
}

/// Creates a new file at `path` with owner-only rights (`0600` on Unix),
/// like the original's `ensureFileExists` + `restrictToOwner` combination
/// but without a window of world-readable permissions.
fn create_owner_only_file(path: &Path) -> io::Result<fs::File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
    }
    #[cfg(not(unix))]
    {
        fs::File::create(path)
    }
}

/// Restricts a secrets file to owner read/write (`0600`), like the
/// original's `restrictToOwner(file, false)`. No-op off Unix, where POSIX
/// permission bits do not exist.
fn restrict_to_owner(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(())
    }
}

/// Atomically replaces `path` with `content`: writes a synced temporary
/// file in the same directory and renames it over `path` (a same-directory
/// rename is atomic on POSIX and Windows), like the original's
/// `atomicWrite`. The temporary file is owner-only (`0600` on Unix) and is
/// removed again when anything fails, so no `.tmp` rest is left behind.
fn write_atomic(path: &Path, content: &str) -> Result<(), SecretStoreError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| {
                SecretStoreError::io(
                    format!("cannot create secrets directory {}", parent.display()),
                    error,
                )
            })?;
        }
    }
    let file_name = path.file_name().map_or_else(
        || "secrets.properties".to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let unique = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = path.with_file_name(format!(".{file_name}.{}.{unique}.tmp", std::process::id()));
    let result = write_atomic_inner(&tmp_path, path, content);
    if result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    result
}

fn write_atomic_inner(tmp_path: &Path, path: &Path, content: &str) -> Result<(), SecretStoreError> {
    let mut file = create_owner_only_file(tmp_path).map_err(|error| {
        SecretStoreError::io(
            format!("cannot create temporary file {}", tmp_path.display()),
            error,
        )
    })?;
    file.write_all(content.as_bytes()).map_err(|error| {
        SecretStoreError::io(
            format!("cannot write temporary file {}", tmp_path.display()),
            error,
        )
    })?;
    file.sync_all().map_err(|error| {
        SecretStoreError::io(
            format!("cannot sync temporary file {}", tmp_path.display()),
            error,
        )
    })?;
    fs::rename(tmp_path, path).map_err(|error| {
        SecretStoreError::io(
            format!("cannot replace {} atomically", path.display()),
            error,
        )
    })?;
    // The rename carries the temporary file's owner-only rights over the
    // target; set them explicitly again like the original's
    // `restrictToOwner` after `atomicStore` (also tightens pre-existing
    // files with looser rights).
    restrict_to_owner(path).map_err(|error| {
        SecretStoreError::io(
            format!("cannot restrict {} to owner-only access", path.display()),
            error,
        )
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    static DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

    /// Temp directory helper like `store.rs`'s `temp_app_paths`.
    fn temp_dir(test: &str) -> PathBuf {
        let unique = DIR_COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "metrolist-secret-store-test-{}-{test}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn secrets_path(dir: &Path) -> PathBuf {
        dir.join("state").join("secrets.properties")
    }

    /// Asserts that no atomic-write temporary file was left behind.
    fn assert_no_tmp_left(dir: &Path) {
        for entry in fs::read_dir(dir).expect("read dir") {
            let name = entry
                .expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned();
            let is_tmp = Path::new(&name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"));
            assert!(!is_tmp, "leftover temporary file: {name}");
        }
    }

    #[test]
    fn memory_store_supports_the_whole_contract() {
        let mut store = MemorySecretStore::new();
        assert_eq!(store.get("missing").expect("get").as_deref(), None);
        assert!(!store.contains("missing").expect("contains"));
        assert_eq!(store.keys().expect("keys"), Vec::<String>::new());

        store.put("b", "2").expect("put b");
        store.put("a", "1").expect("put a");
        store.put("a", "override").expect("put a again");
        assert_eq!(store.get("a").expect("get a").as_deref(), Some("override"));
        assert!(store.contains("a").expect("contains a"));
        // keys() is sorted ascending (BTreeMap order).
        assert_eq!(store.keys().expect("keys"), vec!["a", "b"]);

        assert!(store.remove("a").expect("remove a"));
        assert!(!store.remove("a").expect("remove a again"));
        assert_eq!(store.get("a").expect("get a").as_deref(), None);
        assert!(!store.contains("a").expect("contains a"));
        assert_eq!(store.keys().expect("keys"), vec!["b"]);

        store.flush().expect("flush is a no-op");
        assert_eq!(store.keys().expect("keys"), vec!["b"]);
    }

    #[test]
    fn trait_is_object_safe() {
        let mut store: Box<dyn SecretStore> = Box::new(MemorySecretStore::new());
        store.put("k", "v").expect("put");
        assert_eq!(store.get("k").expect("get").as_deref(), Some("v"));
        assert!(store.contains("k").expect("contains"));
        assert_eq!(store.keys().expect("keys"), vec!["k"]);
        assert!(store.remove("k").expect("remove"));
        store.flush().expect("flush");
    }

    #[test]
    fn error_display_includes_context_and_source() {
        let error = SecretStoreError::io(
            "cannot read secrets file /x",
            io::Error::new(io::ErrorKind::NotFound, "nope"),
        );
        let message = error.to_string();
        assert!(message.contains("cannot read secrets file /x"));
        assert!(message.contains("nope"));
        assert_eq!(SecretStoreError::new("boom").to_string(), "boom");
        // From<io::Error> conversion (repo convention).
        let converted: SecretStoreError = io::Error::other("io").into();
        assert!(converted.to_string().contains("io"));
    }

    #[test]
    fn file_store_open_creates_parents_and_file() {
        let dir = temp_dir("open-creates");
        let path = secrets_path(&dir);
        let store = FileSecretStore::open(&path).expect("open");
        assert!(path.is_file());
        assert!(dir.join("state").is_dir());
        assert_eq!(store.path(), path.as_path());
        assert_eq!(store.keys().expect("keys"), Vec::<String>::new());
        assert_eq!(store.get("anything").expect("get").as_deref(), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_store_empty_file_is_empty_store() {
        let dir = temp_dir("empty-file");
        let path = secrets_path(&dir);
        fs::create_dir_all(path.parent().expect("parent")).expect("create parent");
        fs::write(&path, "").expect("write empty file");
        let store = FileSecretStore::open(&path).expect("open empty file");
        assert_eq!(store.keys().expect("keys"), Vec::<String>::new());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_store_open_fails_on_unreadable_path() {
        let dir = temp_dir("open-fails");
        let path = secrets_path(&dir);
        // A directory where the secrets file should be cannot be read as a file.
        fs::create_dir_all(&path).expect("create dir as file placeholder");
        assert!(FileSecretStore::open(&path).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_store_roundtrip_and_persistence_across_reopen() {
        let dir = temp_dir("roundtrip");
        let path = secrets_path(&dir);
        {
            let mut store = FileSecretStore::open(&path).expect("open");
            store.put("innerTubeCookie", "cookie-value").expect("put");
            store.put("lastFmSession", "session").expect("put");
            store.flush().expect("flush");
            // Atomic write: only the secrets file, no temporary rest.
            assert_no_tmp_left(path.parent().expect("parent"));
            let names: Vec<String> = fs::read_dir(path.parent().expect("parent"))
                .expect("read dir")
                .map(|entry| {
                    entry
                        .expect("dir entry")
                        .file_name()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect();
            assert_eq!(names, vec!["secrets.properties".to_string()]);
        }
        // Persistence: reopening the same file reloads the values.
        let mut reopened = FileSecretStore::open(&path).expect("reopen");
        assert_eq!(
            reopened.get("innerTubeCookie").expect("get").as_deref(),
            Some("cookie-value")
        );
        assert_eq!(
            reopened.keys().expect("keys"),
            vec!["innerTubeCookie", "lastFmSession"]
        );
        assert!(reopened.remove("lastFmSession").expect("remove"));
        reopened.flush().expect("flush");
        assert_no_tmp_left(path.parent().expect("parent"));
        let reopened_again = FileSecretStore::open(&path).expect("reopen again");
        assert_eq!(
            reopened_again.keys().expect("keys"),
            vec!["innerTubeCookie"]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_store_roundtrips_umlauts_and_escapes_via_properties_codec() {
        let dir = temp_dir("escapes");
        let path = secrets_path(&dir);
        let mut store = FileSecretStore::open(&path).expect("open");
        store
            .put("umlaut", "Björk= bjork, BJÖRK")
            .expect("put umlaut");
        store
            .put("escapes", "a=b:c#d!e\\f\n_gh\t")
            .expect("put escapes");
        store
            .put("key with space", " leading space")
            .expect("put spaced key");
        store.flush().expect("flush");
        assert_no_tmp_left(path.parent().expect("parent"));
        // On disk the values are properties-escaped (\uXXXX for non-ASCII).
        let raw = fs::read_to_string(&path).expect("read raw file");
        assert!(
            raw.contains("Bj\\u00f6rk"),
            "raw file must use \\uXXXX escapes: {raw}"
        );
        drop(store);
        let reopened = FileSecretStore::open(&path).expect("reopen");
        assert_eq!(
            reopened.get("umlaut").expect("get").as_deref(),
            Some("Björk= bjork, BJÖRK")
        );
        assert_eq!(
            reopened.get("escapes").expect("get").as_deref(),
            Some("a=b:c#d!e\\f\n_gh\t")
        );
        assert_eq!(
            reopened.get("key with space").expect("get").as_deref(),
            Some(" leading space")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn file_store_restricts_file_to_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("perms");
        let path = secrets_path(&dir);
        let mut store = FileSecretStore::open(&path).expect("open");
        let mode = fs::metadata(&path).expect("metadata").permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "freshly created file must be 0600");
        store.put("k", "v").expect("put");
        store.flush().expect("flush");
        let mode = fs::metadata(&path).expect("metadata").permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "flushed file must be 0600");
        // A pre-existing file with loose rights is tightened on open.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("chmod 644");
        let _ = FileSecretStore::open(&path).expect("reopen");
        let mode = fs::metadata(&path).expect("metadata").permissions().mode();
        assert_eq!(
            mode & 0o777,
            0o600,
            "open must tighten existing files to 0600"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
