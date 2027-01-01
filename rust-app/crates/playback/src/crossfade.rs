//! Playback crossfade logic, ported from the Kotlin original.
//!
//! Source: `shared/src/commonMain/kotlin/com/metrolist/shared/playback/Crossfade.kt`
//! (every ported item comes from this one file).
//!
//! # Ported API
//!
//! - [`PlaybackCrossfadeState`]: the crossfade description (incoming song,
//!   progress, position/duration, optional outgoing song, `is_mix` flag for a
//!   mix blend rather than an ordinary crossfade). It stays generic over the
//!   entry type `T` exactly like the Kotlin original: the controller never
//!   inspects the entries, so unlike `queue.rs` no reduction to a concrete
//!   entry type is needed or useful here.
//! - [`PlaybackCrossfadeController`]: the `start`/`update`/`complete`/`cancel`
//!   state machine. The Kotlin `MutableStateFlow` becomes a plain field with
//!   method-based mutation (see the deviations below).
//! - [`PlaybackCrossfadeSkip`] with [`PLAYBACK_CROSSFADE_SKIP_MS`]: the
//!   audible fade that finishes over 300 ms of playing time after a manual
//!   skip to the incoming track.
//! - [`playback_crossfade_progress`], [`should_start_playback_crossfade`],
//!   [`playback_crossfade_duration_ms`], [`playback_crossfade_gains`],
//!   [`playback_output_gain`] and [`playback_instance_id_for_current_player`]:
//!   the pure helper functions, including the equal-power gain curve with its
//!   progress clamping and `nextDown` edge case.
//!
//! # Not ported (dependencies on types this crate does not have)
//!
//! - `songsShareAlbum` needs the full `SongItem` model (album id/name and
//!   artist ids/names); the playback crate does not depend on the song model.
//! - `playbackNormalizationGain` needs `LoudnessLevel` (its target-LUFS
//!   values) from `com.metrolist.shared.settings`, and the
//!   `PlaybackResource?.normalizationGain()` extension additionally needs
//!   `PlaybackResource` and the global `Settings.shared`. Callers compute the
//!   normalization gain elsewhere and pass it to [`playback_output_gain`]
//!   explicitly.
//!
//! # Documented deviations from the Kotlin original
//!
//! - kotlinx.coroutines is not ported: `PlaybackCrossfadeController` stores
//!   `Option<PlaybackCrossfadeState<T>>` as a plain field, `state()` returns
//!   `Option<&PlaybackCrossfadeState<T>>` for polling instead of exposing a
//!   `StateFlow` to collect, and `start`/`update`/`complete`/`cancel` mutate
//!   the field synchronously. There are no coroutines anywhere in this module.
//! - Kotlin default arguments become explicit parameters: `start` takes
//!   `outgoing_song`, `position_ms`, `duration_ms` and `is_mix`, `update`
//!   takes `position_ms`/`duration_ms` as `Option`s,
//!   `PlaybackCrossfadeSkip::progress` takes `clock_speed` (Kotlin default
//!   1.0), `playback_crossfade_progress` takes `outgoing_has_ended` (Kotlin
//!   default false) and `playback_output_gain` takes `normalization_gain`
//!   (Kotlin default 1.0).
//! - `Pair<Float, Float>` becomes the tuple `(f32, f32)`; the data class
//!   `copy` in `update` becomes direct field mutation that leaves all other
//!   fields untouched.
//! - Kotlin `Long` arithmetic wraps silently on overflow; the port uses
//!   `wrapping_sub`/`wrapping_add` where overflow is representable (position
//!   deltas, accumulated playing time) so debug builds cannot panic and the
//!   behavior matches the JVM. Kotlin `Float.toLong()` (truncating,
//!   saturating, NaN -> 0) maps to Rust's `as i64` cast, which has the same
//!   semantics.
//! - `sin`/`cos` run natively on `f32`; Kotlin/JVM evaluates them in `f64`
//!   and rounds to `Float`, so single results can differ by 1 ulp. Tests
//!   compare against independently computed reference values with a tolerance
//!   instead of bit-exact equality.
//! - Kotlin `coerceIn`/`coerceAtLeast`/`coerceAtMost` on `Float` are mirrored
//!   by the local helpers `coerce_in_f32`, `coerce_at_least_f32` and
//!   `coerce_at_most_f32`, which propagate NaN exactly like Kotlin (Rust's
//!   `f32::max`/`f32::min` would swallow it) and never panic. Kotlin throws
//!   `IllegalArgumentException` for inverted `coerceIn` bounds; that cannot
//!   happen here because every call site uses valid constant bounds. Kotlin
//!   `maxOf` on floats can also propagate NaN; that is unreachable here
//!   because `update` rejects non-finite progress and `start` sets 0.0.
//! - `1f.nextDown()` maps to the private `just_below_one()` helper, which
//!   computes the same value from the bit pattern because `f32::next_down` is
//!   stable only since Rust 1.86 while the workspace MSRV is 1.85.
//! - Kotlin `internal` visibility of `playbackInstanceIdForCurrentPlayer` maps
//!   to `pub` here; narrow it to `pub(crate)` when wiring the module if
//!   crate-internal visibility is wanted.

use std::f32::consts::PI;

/// Length of the audible fade after a manual skip, in playing-time
/// milliseconds, from `Crossfade.kt`.
pub const PLAYBACK_CROSSFADE_SKIP_MS: i64 = 300;

/// Kotlin `coerceIn` for `Float`: clamps `value` into `low..=high` and
/// propagates NaN like Kotlin (all comparisons with NaN are false, so NaN is
/// returned unchanged). Unlike `f32::clamp` this never panics; Kotlin throws
/// `IllegalArgumentException` for `low > high`, which cannot occur at the call
/// sites in this module (valid constant bounds).
fn coerce_in_f32(value: f32, low: f32, high: f32) -> f32 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

/// Kotlin `coerceAtLeast` for `Float`; NaN propagates like in Kotlin, where
/// Rust's `f32::max` would return the bound instead.
fn coerce_at_least_f32(value: f32, low: f32) -> f32 {
    if value < low {
        low
    } else {
        value
    }
}

/// Kotlin `coerceAtMost` for `Float`; NaN propagates like in Kotlin, where
/// Rust's `f32::min` would return the bound instead.
fn coerce_at_most_f32(value: f32, high: f32) -> f32 {
    if value > high {
        high
    } else {
        value
    }
}

/// Kotlin `1f.nextDown()`, the largest `f32` below 1.0. `f32::next_down` is
/// stable only since Rust 1.86 while the workspace MSRV is 1.85, so this
/// computes the same value from the bit pattern (identical for 1.0).
fn just_below_one() -> f32 {
    f32::from_bits(1.0f32.to_bits() - 1)
}

/// Immutable description of an active crossfade, mirroring the Kotlin
/// `PlaybackCrossfadeState<T>` data class.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackCrossfadeState<T> {
    /// The incoming song.
    pub next_song: T,
    /// Fade progress in `0.0..=1.0`.
    pub progress: f32,
    /// Playback position of the incoming song in milliseconds.
    pub position_ms: i64,
    /// Duration of the incoming song in milliseconds, 0 when unknown.
    pub duration_ms: i64,
    /// The outgoing song, `None` when there is none.
    pub outgoing_song: Option<T>,
    /// A mix blend rather than an ordinary crossfade.
    pub is_mix: bool,
}

impl<T> PlaybackCrossfadeState<T> {
    /// Creates a state with the Kotlin constructor defaults: position 0,
    /// duration 0, no outgoing song and no mix blend.
    pub fn new(next_song: T, progress: f32) -> Self {
        Self {
            next_song,
            progress,
            position_ms: 0,
            duration_ms: 0,
            outgoing_song: None,
            is_mix: false,
        }
    }
}

/// Crossfade state machine, mirroring the Kotlin `PlaybackCrossfadeController`.
///
/// The Kotlin original publishes a `MutableStateFlow<PlaybackCrossfadeState<T>?>`
/// and exposes it as a `StateFlow`; this port keeps the state in a plain
/// `Option` field and mutates it through methods (see the module
/// documentation). `None` means no crossfade is active, like Kotlin `null`.
#[derive(Debug)]
pub struct PlaybackCrossfadeController<T> {
    state: Option<PlaybackCrossfadeState<T>>,
}

impl<T> PlaybackCrossfadeController<T> {
    /// Creates a controller with no active crossfade, like the Kotlin initial
    /// `MutableStateFlow` value `null`.
    pub fn new() -> Self {
        Self { state: None }
    }

    /// The current state, `None` when no crossfade is active. This replaces
    /// the Kotlin `StateFlow`; poll it or bind it into the UI state.
    pub fn state(&self) -> Option<&PlaybackCrossfadeState<T>> {
        self.state.as_ref()
    }

    /// Starts a crossfade, mirroring `start`. `position_ms` and `duration_ms`
    /// are clamped to at least 0 (Kotlin `coerceAtLeast(0L)`); pass `None`,
    /// 0 and `false` for the Kotlin defaults of `outgoing_song`,
    /// `position_ms`/`duration_ms` and `is_mix`.
    pub fn start(
        &mut self,
        next_song: T,
        outgoing_song: Option<T>,
        position_ms: i64,
        duration_ms: i64,
        is_mix: bool,
    ) {
        self.state = Some(PlaybackCrossfadeState {
            next_song,
            progress: 0.0,
            position_ms: position_ms.max(0),
            duration_ms: duration_ms.max(0),
            outgoing_song,
            is_mix,
        });
    }

    /// Advances the state, mirroring `update`.
    ///
    /// Does nothing when no crossfade is active or `progress` is not finite.
    /// `progress` is clamped into `0.0..=1.0` and never moves backwards
    /// (Kotlin `maxOf(current.progress, ...)`). `position_ms` only ever
    /// increases (Kotlin `coerceAtLeast(current.positionMs)`); `duration_ms`
    /// replaces the current value whenever it is positive, even with a lower
    /// one (Kotlin `takeIf { it > 0L }`), and `None` keeps the current value.
    /// All other fields (songs, `is_mix`) are preserved like in the Kotlin
    /// `copy` call.
    pub fn update(&mut self, progress: f32, position_ms: Option<i64>, duration_ms: Option<i64>) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if !progress.is_finite() {
            return;
        }
        state.progress = state.progress.max(coerce_in_f32(progress, 0.0, 1.0));
        if let Some(position_ms) = position_ms {
            state.position_ms = position_ms.max(state.position_ms);
        }
        if let Some(duration_ms) = duration_ms {
            if duration_ms > 0 {
                state.duration_ms = duration_ms;
            }
        }
    }

    /// Finishes the crossfade, mirroring `complete()` = `update(1f)`.
    pub fn complete(&mut self) {
        self.update(1.0, None, None);
    }

    /// Cancels the crossfade, mirroring `cancel()` (Kotlin sets the state
    /// flow value to `null`).
    pub fn cancel(&mut self) {
        self.state = None;
    }
}

impl<T> Default for PlaybackCrossfadeController<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// Finishes an audible fade over [`PLAYBACK_CROSSFADE_SKIP_MS`] of playing
/// time after the user skips to the incoming track, mirroring the Kotlin
/// `PlaybackCrossfadeSkip`. Only time ticked while `playing` reports playing
/// counts.
#[derive(Debug, Clone)]
pub struct PlaybackCrossfadeSkip {
    from_progress: f32,
    last_tick_ms: i64,
    playing_ms: i64,
}

impl PlaybackCrossfadeSkip {
    /// Creates a skip fade starting at `from_progress`, with the first tick
    /// baseline at `last_tick_ms`, mirroring the Kotlin constructor.
    pub fn new(from_progress: f32, last_tick_ms: i64) -> Self {
        Self {
            from_progress,
            last_tick_ms,
            playing_ms: 0,
        }
    }

    /// Returns the fade progress at `now_ms`, mirroring `progress`.
    ///
    /// A media-time clock runs at the playback speed, so each playing step is
    /// converted back to playing time by dividing by `clock_speed`
    /// (truncating like Kotlin `Float.toLong()`); backwards clock jumps count
    /// as zero, and every tick moves the baseline to `now_ms`. The result is
    /// `from_progress + (1 - from_progress) * fraction` with `fraction`
    /// clamped into `0.0..=1.0`; like the Kotlin original, the final result
    /// itself is not clamped.
    pub fn progress(&mut self, now_ms: i64, playing: bool, clock_speed: f32) -> f32 {
        if playing {
            let delta_ms = now_ms.wrapping_sub(self.last_tick_ms).max(0);
            let step_ms = (delta_ms as f32 / clock_speed) as i64;
            self.playing_ms = self.playing_ms.wrapping_add(step_ms);
        }
        self.last_tick_ms = now_ms;
        let fraction = coerce_in_f32(
            self.playing_ms as f32 / PLAYBACK_CROSSFADE_SKIP_MS as f32,
            0.0,
            1.0,
        );
        self.from_progress + (1.0 - self.from_progress) * fraction
    }
}

/// The player instance id to use for the current player, mirroring the Kotlin
/// `internal` `playbackInstanceIdForCurrentPlayer`: the crossfade outgoing
/// instance wins when present.
pub fn playback_instance_id_for_current_player(
    playback_instance_id: i64,
    crossfade_outgoing_instance_id: Option<i64>,
) -> i64 {
    crossfade_outgoing_instance_id.unwrap_or(playback_instance_id)
}

/// Crossfade progress from the played position, mirroring
/// `playbackCrossfadeProgress`. An ended outgoing track or a degenerate range
/// (`end_position_ms <= start_position_ms`) finishes the fade; otherwise the
/// position ratio is clamped into `0.0..=1.0`.
pub fn playback_crossfade_progress(
    start_position_ms: i64,
    end_position_ms: i64,
    current_position_ms: i64,
    outgoing_has_ended: bool,
) -> f32 {
    if outgoing_has_ended || end_position_ms <= start_position_ms {
        return 1.0;
    }
    let elapsed = current_position_ms.wrapping_sub(start_position_ms) as f32;
    let total = end_position_ms.wrapping_sub(start_position_ms) as f32;
    coerce_in_f32(elapsed / total, 0.0, 1.0)
}

/// Whether a crossfade should start now, mirroring
/// `shouldStartPlaybackCrossfade`: the incoming track must be rendering, the
/// position must be past 0, and the remaining time
/// (`duration_ms - current_position_ms`) must lie within
/// `1..=fade_duration_ms`.
pub fn should_start_playback_crossfade(
    current_position_ms: i64,
    duration_ms: i64,
    fade_duration_ms: i64,
    incoming_is_rendering: bool,
) -> bool {
    incoming_is_rendering
        && current_position_ms > 0
        && (1..=fade_duration_ms).contains(&duration_ms.wrapping_sub(current_position_ms))
}

/// The effective crossfade duration in milliseconds, mirroring
/// `playbackCrossfadeDurationMs`. Disabled crossfade or a preserved same-album
/// gapless transition give 0; otherwise the minimum of the configured duration
/// clamped into `0..=15_000` and both song durations clamped to at least 0.
pub fn playback_crossfade_duration_ms(
    enabled: bool,
    preserve_same_album_gapless: bool,
    same_album: bool,
    configured_duration_ms: i64,
    outgoing_duration_ms: i64,
    incoming_duration_ms: i64,
) -> i64 {
    if !enabled || (preserve_same_album_gapless && same_album) {
        return 0;
    }
    configured_duration_ms
        .clamp(0, 15_000)
        .min(outgoing_duration_ms.max(0))
        .min(incoming_duration_ms.max(0))
}

/// Equal-power crossfade gains for the outgoing and incoming stream, mirroring
/// `playbackCrossfadeGains`. Returns `(outgoing, incoming)`.
///
/// Non-finite or non-positive progress gives `(1.0, 0.0)`, progress >= 1.0
/// gives `(0.0, 1.0)`. In between, the gains are `cos`/`sin` of
/// `progress * PI/2`, which keeps the summed loudness of two unrelated songs
/// constant (amplitude-linear gains would dip 3 dB mid-fade). Both gains are
/// clamped into `0.0..=1.0` (the outgoing `cos` can turn slightly negative
/// near the end because `PI/2` is rounded in `f32`), and the incoming gain is
/// clamped to the largest `f32` below 1.0 (Kotlin `1f.nextDown()`) so it
/// reaches full scale only through the progress >= 1.0 branch.
pub fn playback_crossfade_gains(progress: f32) -> (f32, f32) {
    if !progress.is_finite() || progress <= 0.0 {
        return (1.0, 0.0);
    }
    if progress >= 1.0 {
        return (0.0, 1.0);
    }
    let angle = progress * (PI / 2.0);
    (
        coerce_in_f32(angle.cos(), 0.0, 1.0),
        coerce_in_f32(angle.sin(), 0.0, just_below_one()),
    )
}

/// The final output gain, mirroring `playbackOutputGain`: the requested volume
/// clamped into `0.0..=1.0` times the normalization gain (at least 0), clamped
/// to at most 1.0, times the sleep-timer and transition gains clamped into
/// `0.0..=1.0`. Pass 1.0 for the Kotlin default `normalizationGain`.
pub fn playback_output_gain(
    requested_volume: f32,
    sleep_timer_gain: f32,
    transition_gain: f32,
    normalization_gain: f32,
) -> f32 {
    coerce_at_most_f32(
        coerce_in_f32(requested_volume, 0.0, 1.0) * coerce_at_least_f32(normalization_gain, 0.0),
        1.0,
    ) * coerce_in_f32(sleep_timer_gain, 0.0, 1.0)
        * coerce_in_f32(transition_gain, 0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asserts that `actual` is within `tolerance` of `expected`.
    fn assert_close(actual: f32, expected: f32, tolerance: f32) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn state_new_uses_kotlin_defaults() {
        let state = PlaybackCrossfadeState::new("song".to_string(), 0.25);
        assert_eq!(state.next_song, "song");
        assert_eq!(state.progress, 0.25);
        assert_eq!(state.position_ms, 0);
        assert_eq!(state.duration_ms, 0);
        assert_eq!(state.outgoing_song, None);
        assert!(!state.is_mix);
    }

    #[test]
    fn gains_edge_cases_are_exact() {
        // Non-finite or non-positive progress: full outgoing, silent incoming.
        assert_eq!(playback_crossfade_gains(0.0), (1.0, 0.0));
        assert_eq!(playback_crossfade_gains(-0.25), (1.0, 0.0));
        assert_eq!(playback_crossfade_gains(f32::NAN), (1.0, 0.0));
        assert_eq!(playback_crossfade_gains(f32::INFINITY), (1.0, 0.0));
        assert_eq!(playback_crossfade_gains(f32::NEG_INFINITY), (1.0, 0.0));
        // Completed fade: silent outgoing, full incoming.
        assert_eq!(playback_crossfade_gains(1.0), (0.0, 1.0));
        assert_eq!(playback_crossfade_gains(1.5), (0.0, 1.0));
    }

    #[test]
    fn gains_match_independent_reference_values() {
        // Reference values computed independently from the unit circle:
        // angle = progress * PI/2, gains = (cos(angle), sin(angle)).
        let cases: [(f32, f32, f32); 3] = [
            // progress 0.25 -> angle PI/8
            (0.25, 0.923_879_5, 0.382_683_43),
            // progress 0.5 -> angle PI/4
            (0.5, 0.707_106_77, 0.707_106_77),
            // progress 0.75 -> angle 3*PI/8
            (0.75, 0.382_683_43, 0.923_879_5),
        ];
        for (progress, expected_outgoing, expected_incoming) in cases {
            let (outgoing, incoming) = playback_crossfade_gains(progress);
            assert_close(outgoing, expected_outgoing, 1e-6);
            assert_close(incoming, expected_incoming, 1e-6);
        }
    }

    #[test]
    fn gains_are_equal_power() {
        // cos^2 + sin^2 == 1: the summed power stays constant across the fade
        // (an amplitude-linear blend would dip to 0.5 mid-fade).
        for step in 1..20 {
            let progress = step as f32 / 20.0;
            let (outgoing, incoming) = playback_crossfade_gains(progress);
            let power = outgoing * outgoing + incoming * incoming;
            assert_close(power, 1.0, 1e-5);
        }
        // Mid-fade both streams play at 1/sqrt(2) (about -3 dB each).
        let (outgoing, incoming) = playback_crossfade_gains(0.5);
        assert_close(outgoing, 0.707_106_77, 1e-6);
        assert_close(incoming, 0.707_106_77, 1e-6);
    }

    #[test]
    fn gains_incoming_never_reaches_full_scale_before_progress_one() {
        // Kotlin clamps the incoming gain to 1f.nextDown() so the incoming
        // stream reaches full scale only through the progress >= 1 branch.
        let below_one = just_below_one();
        let (outgoing, incoming) = playback_crossfade_gains(below_one);
        assert_eq!(incoming, below_one);
        assert!(incoming < 1.0);
        // The outgoing gain has (almost) vanished; because PI/2 is rounded in
        // f32, cos can turn slightly negative and is then clamped to 0.
        assert!((0.0..=1e-6).contains(&outgoing));
        // ... while progress 1.0 takes the early-exit branch with full scale.
        assert_eq!(playback_crossfade_gains(1.0), (0.0, 1.0));
    }

    #[test]
    fn gains_are_monotonic() {
        let mut previous = playback_crossfade_gains(0.0);
        for step in 1..=20 {
            let progress = step as f32 / 20.0;
            let current = playback_crossfade_gains(progress);
            assert!(current.0 <= previous.0, "outgoing rose at {progress}");
            assert!(current.1 >= previous.1, "incoming fell at {progress}");
            previous = current;
        }
    }

    #[test]
    fn controller_start_sets_initial_state_with_clamped_times() {
        let mut controller = PlaybackCrossfadeController::new();
        assert!(controller.state().is_none());
        controller.start("next".to_string(), Some("old".to_string()), -50, -100, true);
        let state = controller.state().unwrap();
        assert_eq!(state.next_song, "next");
        assert_eq!(state.outgoing_song.as_deref(), Some("old"));
        assert_eq!(state.progress, 0.0);
        // Negative times are clamped to 0 like Kotlin coerceAtLeast(0L).
        assert_eq!(state.position_ms, 0);
        assert_eq!(state.duration_ms, 0);
        assert!(state.is_mix);
    }

    #[test]
    fn controller_update_and_complete_without_start_are_noops() {
        let mut controller = PlaybackCrossfadeController::<String>::new();
        controller.update(0.5, Some(100), Some(200));
        controller.complete();
        controller.cancel();
        assert!(controller.state().is_none());
    }

    #[test]
    fn controller_update_ignores_non_finite_progress() {
        let mut controller = PlaybackCrossfadeController::new();
        controller.start("a".to_string(), None, 0, 0, false);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            controller.update(bad, Some(500), Some(500));
            let state = controller.state().unwrap();
            assert_eq!(state.progress, 0.0);
            assert_eq!(state.position_ms, 0);
            assert_eq!(state.duration_ms, 0);
        }
    }

    #[test]
    fn controller_progress_is_clamped_and_never_decreases() {
        let mut controller = PlaybackCrossfadeController::new();
        controller.start("a".to_string(), None, 0, 0, false);
        controller.update(0.4, None, None);
        assert_eq!(controller.state().unwrap().progress, 0.4);
        // Lower progress is ignored (Kotlin maxOf with the current value).
        controller.update(0.2, None, None);
        assert_eq!(controller.state().unwrap().progress, 0.4);
        // Out-of-range progress is clamped into 0..=1.
        controller.update(1.7, None, None);
        assert_eq!(controller.state().unwrap().progress, 1.0);
        controller.update(-3.0, None, None);
        assert_eq!(controller.state().unwrap().progress, 1.0);
    }

    #[test]
    fn controller_position_never_decreases_and_duration_must_be_positive() {
        let mut controller = PlaybackCrossfadeController::new();
        controller.start("a".to_string(), None, 100, 5000, false);
        controller.update(0.1, Some(50), Some(4000));
        {
            let state = controller.state().unwrap();
            // Kotlin coerceAtLeast(current.positionMs): 50 loses to 100.
            assert_eq!(state.position_ms, 100);
            // Kotlin takeIf { it > 0L }: any positive duration replaces the
            // current one, even a lower one.
            assert_eq!(state.duration_ms, 4000);
        }
        controller.update(0.2, Some(250), Some(0));
        controller.update(0.3, Some(200), Some(-10));
        controller.update(0.4, None, None);
        let state = controller.state().unwrap();
        assert_eq!(state.position_ms, 250);
        assert_eq!(state.duration_ms, 4000);
    }

    #[test]
    fn controller_complete_and_cancel() {
        let mut controller = PlaybackCrossfadeController::new();
        controller.start("a".to_string(), None, 100, 5000, false);
        controller.update(0.3, None, None);
        controller.complete();
        let state = controller.state().unwrap();
        assert_eq!(state.progress, 1.0);
        assert_eq!(state.position_ms, 100);
        assert_eq!(state.duration_ms, 5000);
        controller.cancel();
        assert!(controller.state().is_none());
        // Starting again after a cancel works like a fresh start.
        controller.start("b".to_string(), None, 0, 0, false);
        let state = controller.state().unwrap();
        assert_eq!(state.progress, 0.0);
        assert_eq!(state.next_song, "b");
    }

    #[test]
    fn controller_update_preserves_songs_and_mix_flag() {
        let mut controller = PlaybackCrossfadeController::new();
        controller.start("new".to_string(), Some("old".to_string()), 100, 2000, true);
        controller.update(0.5, Some(150), Some(2500));
        controller.complete();
        let state = controller.state().unwrap();
        // The Kotlin copy(...) call leaves these fields untouched.
        assert_eq!(state.next_song, "new");
        assert_eq!(state.outgoing_song.as_deref(), Some("old"));
        assert!(state.is_mix);
        assert_eq!(state.position_ms, 150);
        assert_eq!(state.duration_ms, 2500);
        assert_eq!(state.progress, 1.0);
    }

    #[test]
    fn skip_fade_counts_only_playing_time() {
        let mut skip = PlaybackCrossfadeSkip::new(0.0, 0);
        // Paused ticks move the baseline but accumulate nothing.
        assert_eq!(skip.progress(100, false, 1.0), 0.0);
        assert_eq!(skip.progress(200, false, 1.0), 0.0);
        // 150 ms of playing time since the last tick: half of the 300 ms fade.
        assert_eq!(skip.progress(350, true, 1.0), 0.5);
        // Another 300 ms: 450 ms total, clamped to the end of the fade.
        assert_eq!(skip.progress(650, true, 1.0), 1.0);
        assert_eq!(skip.progress(900, true, 1.0), 1.0);
    }

    #[test]
    fn skip_fade_starts_from_the_given_progress() {
        let mut skip = PlaybackCrossfadeSkip::new(0.5, 0);
        // Half of the fade done: 0.5 + (1 - 0.5) * 0.5.
        assert_eq!(skip.progress(150, true, 1.0), 0.75);
        assert_eq!(skip.progress(300, true, 1.0), 1.0);
    }

    #[test]
    fn skip_fade_converts_media_time_by_clock_speed() {
        // 600 ms of media time at 2x speed is 300 ms of playing time.
        let mut skip = PlaybackCrossfadeSkip::new(0.0, 0);
        assert_eq!(skip.progress(600, true, 2.0), 1.0);
        // Fractional steps truncate toward zero like Kotlin Float.toLong():
        // 100 ms at 3x speed is 33.33... ms, counted as 33 ms.
        let mut skip = PlaybackCrossfadeSkip::new(0.0, 0);
        assert_eq!(skip.progress(100, true, 3.0), 33.0 / 300.0);
    }

    #[test]
    fn skip_fade_ignores_backwards_clock_jumps() {
        let mut skip = PlaybackCrossfadeSkip::new(0.0, 1000);
        // The negative delta is coerced to zero, but the baseline still moves.
        assert_eq!(skip.progress(500, true, 1.0), 0.0);
        assert_eq!(skip.progress(800, true, 1.0), 1.0);
    }

    #[test]
    fn crossfade_progress_reference_values_and_clamping() {
        assert_eq!(playback_crossfade_progress(1000, 5000, 3000, false), 0.5);
        assert_eq!(playback_crossfade_progress(0, 100, 25, false), 0.25);
        // The ratio is clamped into 0..=1.
        assert_eq!(playback_crossfade_progress(1000, 5000, 500, false), 0.0);
        assert_eq!(playback_crossfade_progress(1000, 5000, 6000, false), 1.0);
        // Degenerate ranges and an ended outgoing track finish the fade.
        assert_eq!(playback_crossfade_progress(1000, 1000, 1000, false), 1.0);
        assert_eq!(playback_crossfade_progress(5000, 1000, 3000, false), 1.0);
        assert_eq!(playback_crossfade_progress(1000, 5000, 1000, true), 1.0);
    }

    #[test]
    fn should_start_crossfade_boundaries() {
        // The remaining time must lie within 1..=fadeDurationMs.
        assert!(should_start_playback_crossfade(9000, 10000, 1000, true)); // 1000 left
        assert!(should_start_playback_crossfade(9999, 10000, 1000, true)); // 1 left
        assert!(!should_start_playback_crossfade(8999, 10000, 1000, true)); // 1001 left
        assert!(!should_start_playback_crossfade(10000, 10000, 1000, true)); // 0 left
        assert!(!should_start_playback_crossfade(11000, 10000, 1000, true)); // negative
        assert!(!should_start_playback_crossfade(0, 10000, 1000, true)); // position 0
        assert!(!should_start_playback_crossfade(9000, 10000, 1000, false)); // not rendering
        assert!(!should_start_playback_crossfade(9000, 10000, 0, true)); // empty range
    }

    #[test]
    fn crossfade_duration_ms_rules() {
        // Disabled or preserved same-album gapless: no crossfade.
        assert_eq!(
            playback_crossfade_duration_ms(false, false, false, 5000, 9000, 9000),
            0
        );
        assert_eq!(
            playback_crossfade_duration_ms(true, true, true, 5000, 9000, 9000),
            0
        );
        // Preserved gapless only matters for the same album.
        assert_eq!(
            playback_crossfade_duration_ms(true, true, false, 5000, 9000, 9000),
            5000
        );
        // The configured duration is clamped into 0..=15_000.
        assert_eq!(
            playback_crossfade_duration_ms(true, false, false, 20000, 20000, 20000),
            15000
        );
        assert_eq!(
            playback_crossfade_duration_ms(true, false, false, -5, 9000, 9000),
            0
        );
        // The result is the minimum of all three durations.
        assert_eq!(
            playback_crossfade_duration_ms(true, false, false, 20000, 9000, 9000),
            9000
        );
        assert_eq!(
            playback_crossfade_duration_ms(true, false, false, 5000, 3000, 8000),
            3000
        );
        assert_eq!(
            playback_crossfade_duration_ms(true, false, false, 5000, 8000, 2000),
            2000
        );
        // Negative song durations count as 0.
        assert_eq!(
            playback_crossfade_duration_ms(true, false, false, 5000, -1, 8000),
            0
        );
        assert_eq!(
            playback_crossfade_duration_ms(true, false, false, 5000, 8000, -1),
            0
        );
    }

    #[test]
    fn output_gain_mixing_clamping_and_nan() {
        assert_eq!(playback_output_gain(0.8, 1.0, 1.0, 1.0), 0.8);
        // The requested volume is clamped into 0..=1.
        assert_eq!(playback_output_gain(1.5, 1.0, 1.0, 1.0), 1.0);
        // Volume times normalization gain is clamped to at most 1.
        assert_eq!(playback_output_gain(0.5, 1.0, 1.0, 2.0), 1.0);
        assert_eq!(playback_output_gain(1.0, 1.0, 1.0, 2.0), 1.0);
        // A negative normalization gain counts as 0.
        assert_eq!(playback_output_gain(0.5, 1.0, 1.0, -1.0), 0.0);
        // Sleep-timer and transition gains are clamped into 0..=1.
        assert_eq!(playback_output_gain(0.5, 2.0, 1.0, 1.0), 0.5);
        assert_eq!(playback_output_gain(0.5, 1.0, -1.0, 1.0), 0.0);
        assert_eq!(playback_output_gain(0.5, 0.5, 0.5, 1.0), 0.125);
        // NaN propagates through the Kotlin coerceIn/coerceAtLeast/coerceAtMost
        // chain; Rust's f32::max/f32::min would swallow it instead.
        assert!(playback_output_gain(f32::NAN, 1.0, 1.0, 1.0).is_nan());
        assert!(playback_output_gain(0.5, 1.0, 1.0, f32::NAN).is_nan());
    }

    #[test]
    fn instance_id_prefers_the_outgoing_instance() {
        assert_eq!(playback_instance_id_for_current_player(7, None), 7);
        assert_eq!(playback_instance_id_for_current_player(7, Some(9)), 9);
        assert_eq!(playback_instance_id_for_current_player(7, Some(7)), 7);
    }
}
