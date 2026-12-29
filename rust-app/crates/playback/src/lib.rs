//! Playback crate.
//!
//! Contract scope (see `ARCHITECTURE.md`): player engine abstraction
//! (play/pause/seek/queue/repeat/shuffle/sleep timer), audio output on
//! Linux and Windows, video playback, downloads and casting. The Kotlin
//! original's engine choice and codec pipeline are documented in
//! `docs/inventory/`; native libraries used here are listed in
//! `DEPENDENCIES.md` with purpose and license.
