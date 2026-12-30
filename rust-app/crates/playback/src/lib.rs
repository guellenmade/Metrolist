//! Playback crate.
//!
//! Contract scope (see `ARCHITECTURE.md`): player engine abstraction
//! (play/pause/seek/queue/repeat/shuffle/sleep timer), audio output on
//! Linux and Windows, video playback, downloads and casting. The Kotlin
//! original's engine choice and codec pipeline are documented in
//! `docs/inventory/`; native libraries used here are listed in
//! `DEPENDENCIES.md` with purpose and license.
//!
//! Currently implemented and tested:
//! * [`queue`]: the queue order core (`MusicQueue`) ported from
//!   `MusicQueue.kt`/`QueueEnqueue.kt`/`QueueSource.kt`/`SpreadShuffle.kt`,
//!   with entries reduced to key, song id and title.

pub mod queue;

pub use queue::{MusicQueue, QueueEntry, QueueSnapshot};
