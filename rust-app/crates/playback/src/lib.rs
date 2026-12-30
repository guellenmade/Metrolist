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
//! * [`equalizer`]: the parametric equalizer DSP (RBJ biquad chain, preamp,
//!   limiter) and profile model with the 11 presets, ported from
//!   `ParametricEqualizer.kt`/`EqualizerProfiles.kt`.

pub mod equalizer;
pub mod queue;

pub use equalizer::{
    create_equalizer_bands, parse_parametric_eq, EqualizerConfiguration, EqualizerError,
    EqualizerPreset, EqualizerProfile, FilterType, ParametricEqBand, ParametricEqualizer,
    MAX_AUDIO_BOOST_DB, MAX_EQUALIZER_BANDS, MAX_EQUALIZER_BAND_GAIN_DB, MAX_EQUALIZER_FREQUENCY,
    MIN_AUDIO_PREAMP_DB, MIN_EQUALIZER_BAND_GAIN_DB, MIN_EQUALIZER_FREQUENCY,
};
pub use queue::{MusicQueue, QueueEntry, QueueSnapshot};
