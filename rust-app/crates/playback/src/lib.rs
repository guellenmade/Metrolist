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
//! * [`crossfade`]: the crossfade state machine, skip fade and gain math,
//!   ported from `Crossfade.kt`.
//! * [`sleep_timer`]: the sleep timer state, deadline/fade-out math and
//!   playlist-end/live checks, ported from `SleepTimerController.kt`,
//!   `SleepTimerDefaults.kt`, `QueueSource.kt` and the desktop
//!   `SleepTimerDeadline.kt`/`DesktopQueueTransitions.kt`.
//! * [`decoder`]: the FFmpeg audio decoder slice (`decode_audio_file`),
//!   demuxing and decoding the first audio stream of a local file or HLS
//!   playlist to interleaved `f32` PCM via `ffmpeg-next` 9.1 (dynamically
//!   linked against the system FFmpeg), verified against the original's
//!   media fixtures and the ffmpeg CLI reference.
//! * [`audio_out`]: cpal-based audio output — device enumeration, pure
//!   config negotiation (`choose_output_config`) and `play_buffer` with a
//!   `PlaybackHandle`; live playback is an opt-in `#[ignore]` test.
//! * [`player`]: the pure DSP chain (`process_buffer`/`process_file`):
//!   decoded PCM through the parametric equalizer and the crossfade output
//!   gain, fully testable without audio hardware.

pub mod audio_out;
pub mod crossfade;
pub mod decoder;
pub mod equalizer;
pub mod player;
pub mod queue;
pub mod sleep_timer;

pub use audio_out::{
    choose_output_config, list_output_devices, play_buffer, AudioOutError, ChosenConfig,
    ConfigRange, OutputDeviceInfo, PlaybackHandle, SampleFormatInfo,
};
pub use decoder::{decode_audio_file, DecodeError, DecodedAudio};
pub use player::{process_buffer, process_file, PlaybackGains, PlayerError};

pub use crossfade::{
    playback_crossfade_duration_ms, playback_crossfade_gains, playback_crossfade_progress,
    playback_instance_id_for_current_player, playback_output_gain, should_start_playback_crossfade,
    PlaybackCrossfadeController, PlaybackCrossfadeSkip, PlaybackCrossfadeState,
    PLAYBACK_CROSSFADE_SKIP_MS,
};
pub use equalizer::{
    create_equalizer_bands, parse_parametric_eq, EqualizerConfiguration, EqualizerError,
    EqualizerPreset, EqualizerProfile, FilterType, ParametricEqBand, ParametricEqualizer,
    MAX_AUDIO_BOOST_DB, MAX_EQUALIZER_BANDS, MAX_EQUALIZER_BAND_GAIN_DB, MAX_EQUALIZER_FREQUENCY,
    MIN_AUDIO_PREAMP_DB, MIN_EQUALIZER_BAND_GAIN_DB, MIN_EQUALIZER_FREQUENCY,
};
pub use queue::{MusicQueue, QueueEntry, QueueSnapshot};
pub use sleep_timer::{
    current_track_remaining_ms, deadline_fade_gain, end_of_song_sleep_timer_progress,
    is_at_playlist_end, is_auto_mix_queue_source, is_live_for_sleep_timer,
    is_recommendation_generated_queue_source, is_recommended_queue_source, remaining_output_ms,
    sleep_timer_phase, FadeOut, LivePlaybackResource, SleepTimerDeadline, SleepTimerDefaults,
    SleepTimerPhase, SleepTimerState, FADE_DURATION_MS, QUEUE_SOURCE_ADDED_MANUALLY,
    QUEUE_SOURCE_AUTO_MIX, QUEUE_SOURCE_RECOMMENDED,
};
