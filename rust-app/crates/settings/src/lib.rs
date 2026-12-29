//! Settings crate.
//!
//! Contract scope (see `ARCHITECTURE.md`): typed access to all preference
//! keys of the Kotlin original (`PreferenceKeys.kt` / `Settings`), persistence
//! at the same per-platform locations (Linux XDG, Windows %APPDATA%) and
//! lossless migration of existing user settings. Implementation status is
//! tracked in `FEATURE_PARITY.md`.
