//! Settings crate.
//!
//! Contract scope (see `ARCHITECTURE.md`): typed access to all preference
//! keys of the Kotlin original (`PreferenceKeys.kt` / `Settings`), persistence
//! at the same per-platform locations (Linux XDG, Windows user-profile-based
//! XDG scheme, portable mode) and lossless migration of existing user
//! settings. Implementation status is tracked in `FEATURE_PARITY.md`.
//!
//! Currently implemented and tested:
//! * [`paths`]: XDG base directory and application path resolution
//!   compatible with the original (`XdgUtils`, `PortableMode`),
//! * [`properties`]: `java.util.Properties`-compatible load/store for
//!   reading and writing existing `settings.properties` files without
//!   data loss,
//! * [`store`]: typed settings store over `settings.properties` with the
//!   original's lenient getter semantics, blob-key routing, atomic writes
//!   and batch application for backup restores,
//! * [`secret_store`]: the `SecretStore` contract with the file-backed
//!   fallback (`FileSecretStore`) and in-memory store,
//! * [`secret_store_secret_service`] (Linux only): the Secret Service
//!   (libsecret-compatible) [`SecretStore`] implementation ported from
//!   `LinuxSecretServiceWriter.kt`/`PlatformSettings.desktop.kt`.

pub mod keys;
pub mod keys_delegate;
pub mod keys_public;
pub mod paths;
pub mod properties;
pub mod secret_store;
#[cfg(target_os = "linux")]
pub mod secret_store_secret_service;
pub mod store;

pub use keys::{is_secret_key, secret_settings_keys, SECRET_SETTING_KEYS};
pub use keys_delegate::{is_delegate_setting_key, DELEGATE_SETTING_KEYS};
pub use keys_public::{is_public_setting_key, public_setting_keys, PUBLIC_SETTING_KEYS};
pub use paths::{AppPaths, BaseDirs};
pub use properties::{load, store, Properties};
pub use secret_store::{FileSecretStore, MemorySecretStore, SecretStore, SecretStoreError};
#[cfg(target_os = "linux")]
pub use secret_store_secret_service::SecretServiceStore;
pub use store::{format_java_float, AppliedBatch, SettingEntry, SettingsStore};
