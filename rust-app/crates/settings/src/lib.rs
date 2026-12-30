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
//!   data loss.

pub mod paths;
pub mod properties;

pub use paths::{AppPaths, BaseDirs};
pub use properties::{load, store, Properties};
