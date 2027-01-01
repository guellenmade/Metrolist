//! Sleep timer core logic, ported from the Kotlin original.
//!
//! Sources:
//!
//! - `shared/src/commonMain/kotlin/com/metrolist/shared/playback/SleepTimerController.kt`
//!   (state model, playlist-end and live checks, fade-out gain math, deadline
//!   math, current-track remaining time)
//! - `shared/src/commonMain/kotlin/com/metrolist/shared/playback/SleepTimerDefaults.kt`
//!   (default timer configuration)
//! - `shared/src/commonMain/kotlin/com/metrolist/shared/playback/QueueSource.kt`
//!   (queue-source string classification needed by `isAtPlaylistEnd`)
//! - `desktopApp/src/jvmMain/kotlin/com/metrolist/desktop/state/playback/SleepTimerDeadline.kt`
//!   (deadline with injectable clock, countdown phases, fade gain, end-of-song
//!   progress)
//! - `desktopApp/src/jvmMain/kotlin/com/metrolist/desktop/state/playback/DesktopQueueTransitions.kt`
//!   (`desktopRemainingOutputMs`)
//!
//! # Ported API
//!
//! - [`SleepTimerState`]: the timer state as a plain struct with the Kotlin
//!   defaults.
//! - [`SleepTimerDefaults`]: the default timer configuration.
//! - [`SleepTimerDeadline`]: deadline/remaining math with an injectable clock,
//!   mirroring both the controller's `elapsedRealtimeMs` deadline and the
//!   desktop `SleepTimerDeadline`.
//! - [`remaining_output_ms`]: remaining output time under playback speed
//!   (`desktopRemainingOutputMs`).
//! - [`end_of_song_sleep_timer_progress`]: per-sample remaining output time and
//!   progress in `0..=1` (`endOfSongSleepTimerProgress` without the `Flow`).
//! - [`current_track_remaining_ms`]: remaining track time without speed
//!   (`currentTrackRemainingMs` and the progress collector of
//!   `armStopAfterCurrentSong`).
//! - [`FadeOut`] with [`FADE_DURATION_MS`]: the controller's fade-out state
//!   (`fadeDurationMs`, `appliedGain`, `updateFade`, `applyGain`, `resetTimer`)
//!   without player side effects.
//! - [`sleep_timer_phase`], [`SleepTimerPhase`] and [`deadline_fade_gain`]:
//!   the pure decisions of the desktop `awaitExpiry` loop.
//! - [`is_at_playlist_end`] with [`is_recommendation_generated_queue_source`],
//!   [`is_recommended_queue_source`], [`is_auto_mix_queue_source`] and the
//!   queue-source constants: the playlist-end predicate of
//!   `SleepTimerController.kt`.
//! - [`is_live_for_sleep_timer`] with [`LivePlaybackResource`]: the live check
//!   `SongItem?.isLiveForSleepTimer`.
//!
//! # Documented deviations from the Kotlin original
//!
//! - Coroutines, `StateFlow` and `Flow` are not ported. The
//!   `SleepTimerController` class itself (timer and playlist `Job`s, the
//!   500 ms update loop with `subscriptionCount`-based waiting, the
//!   `stopAtEndOfPlaylist` arm/disarm collector) and the desktop
//!   `awaitExpiry` suspend loop are control flow around the ported pure
//!   functions; `endOfSongSleepTimerProgress` is ported per sample, without
//!   the `combine` flow. [`SleepTimerState`] replaces the `MutableStateFlow`.
//! - The `SleepTimerPlayer` interface is not ported (it belongs to the player
//!   engine layer). Player side effects (`pause`, `setSleepTimerGain`,
//!   `pauseAtEndOfMediaItems`, `cancelCrossfadeTransition`) are caller
//!   responsibilities; [`FadeOut::update`] returns `None` where Kotlin
//!   `applyGain` returns early, so callers know when the gain changed.
//! - Settings persistence is not ported. The Kotlin `SongItem` and
//!   `PlaybackResource` models are not ported either:
//!   [`is_live_for_sleep_timer`] takes the reduced inputs (song id, song live
//!   flag, [`LivePlaybackResource`]); the `SongItem.isLive` derivation from
//!   `musicVideoType` and `duration` stays with the model layer.
//! - `isAtPlaylistEnd` is adapted, not wired to `crate::queue::MusicQueue`:
//!   the Kotlin extension runs on `MusicQueueState`, whose entries carry full
//!   `SongItem`s with `queueSourceTitle`, while the ported `QueueEntry`
//!   deliberately reduces songs to key, id and title (see the `queue` module
//!   documentation) and this port may not change that file. Treating every
//!   entry as manually queued would make the predicate wrong, so
//!   [`is_at_playlist_end`] takes the per-entry queue-source titles, the
//!   current index and the continuation flag directly; the string
//!   classification of `QueueSource.kt` is ported here so the logic is
//!   complete. Wiring it to a concrete queue is left to the player layer.
//! - No default clock is provided. Kotlin defaults to
//!   `System::currentTimeMillis` (desktop) resp. a monotonic `TimeSource`
//!   (controller); which std clock to use (`SystemTime` vs `Instant`) is a
//!   caller decision, so [`SleepTimerDeadline::new`] requires one.
//! - Kotlin `Long` arithmetic wraps silently on overflow; the port uses
//!   `wrapping_add`/`wrapping_sub` to match that and to avoid debug-build
//!   panics.
//! - Float semantics match Kotlin: `Long / Float` converts to `Float` (f32,
//!   with the same precision loss for large values), and Kotlin
//!   `Float.toLong()` truncation maps to `as i64` (both truncate toward zero;
//!   NaN maps to 0 and +/-infinity saturates to `i64::MIN`/`i64::MAX` in
//!   both).
//! - [`current_track_remaining_ms`] ignores playback speed while
//!   [`remaining_output_ms`] applies it; that asymmetry between the
//!   controller and the desktop code paths exists in the original and is
//!   preserved.
//! - [`SleepTimerDefaults::duration_ms`] is a port addition for convenience;
//!   Kotlin callers multiply `durationMinutes` by 60_000 themselves.
//! - Names use Rust casing (`is_at_playlist_end` for `isAtPlaylistEnd`);
//!   Kotlin `data class` `copy()` maps to struct update syntax.

/// Queue-source title of manually added songs, from `QueueSource.kt`.
pub const QUEUE_SOURCE_ADDED_MANUALLY: &str = "metrolist:queue-source:added-manually";
/// Queue-source title of auto-mix songs, from `QueueSource.kt`.
pub const QUEUE_SOURCE_AUTO_MIX: &str = "metrolist:queue-source:auto-mix";
/// Queue-source title of recommended songs, from `QueueSource.kt`.
pub const QUEUE_SOURCE_RECOMMENDED: &str = "metrolist:queue-source:recommended";

/// Fade duration cap in milliseconds, from `FADE_DURATION_MS` in
/// `SleepTimerController.kt` and the 60_000 ms literals of
/// `SleepTimerDeadline.kt`.
pub const FADE_DURATION_MS: i64 = 60_000;

/// Milliseconds per minute, used by [`SleepTimerDefaults::duration_ms`].
const MS_PER_MINUTE: i64 = 60_000;

/// State of the sleep timer, mirroring the Kotlin `SleepTimerState` data
/// class. The Kotlin defaults are reproduced by [`Default`]; the controller's
/// `copy()` calls map to struct update syntax.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepTimerState {
    /// Whether a sleep timer is running.
    pub is_active: bool,
    /// Remaining time in milliseconds, `None` when unknown (e.g. while
    /// waiting for the playlist end).
    pub remaining_ms: Option<i64>,
    /// Total timer duration in milliseconds, `None` when unknown.
    pub total_duration_ms: Option<i64>,
    /// Whether playback stops after the current song.
    pub stop_after_current_song: bool,
    /// Whether the volume fades out before stopping.
    pub fade_out: bool,
    /// Whether a duration timer finishes the current song instead of stopping
    /// immediately.
    pub finish_current_song: bool,
    /// Whether fade-out is supported by the current output.
    pub is_fade_out_available: bool,
    /// Whether playback stops at the end of the playlist.
    pub stop_at_end_of_playlist: bool,
}

impl Default for SleepTimerState {
    /// The Kotlin constructor defaults; note that `is_fade_out_available`
    /// defaults to `true`, not `false`.
    fn default() -> Self {
        Self {
            is_active: false,
            remaining_ms: None,
            total_duration_ms: None,
            stop_after_current_song: false,
            fade_out: false,
            finish_current_song: false,
            is_fade_out_available: true,
            stop_at_end_of_playlist: false,
        }
    }
}

/// Default sleep timer configuration, mirroring the Kotlin
/// `SleepTimerDefaults` data class. Settings persistence around it is not
/// ported (see the module documentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepTimerDefaults {
    /// Default timer duration in minutes.
    pub duration_minutes: u32,
    /// Whether a duration timer finishes the current song by default.
    pub finish_current_song: bool,
    /// Whether timers fade out by default.
    pub fade_out: bool,
}

impl Default for SleepTimerDefaults {
    /// The Kotlin defaults: 15 minutes, no finish-current-song, no fade-out.
    fn default() -> Self {
        Self {
            duration_minutes: 15,
            finish_current_song: false,
            fade_out: false,
        }
    }
}

impl SleepTimerDefaults {
    /// The default duration in milliseconds (`duration_minutes * 60_000`).
    /// Port addition; Kotlin callers multiply the minutes themselves.
    pub fn duration_ms(&self) -> i64 {
        i64::from(self.duration_minutes) * MS_PER_MINUTE
    }
}

/// Deadline of a duration-based sleep timer, mirroring the desktop
/// `SleepTimerDeadline` and the deadline math of the controller's `start()`
/// (`deadline = elapsedRealtimeMs() + durationMs`).
///
/// The clock is injected like the Kotlin `now: () -> Long` constructor
/// parameter and is called once at construction to fix the deadline; tests
/// use fixed or manually advanced clocks. No default clock is provided (see
/// the module documentation).
pub struct SleepTimerDeadline {
    deadline_ms: i64,
    now: Box<dyn Fn() -> i64>,
}

impl SleepTimerDeadline {
    /// Creates a deadline `duration_ms` after the current clock value,
    /// mirroring the Kotlin constructor (`deadlineMs = now() + durationMs`).
    pub fn new(duration_ms: i64, now: impl Fn() -> i64 + 'static) -> Self {
        let deadline_ms = now().wrapping_add(duration_ms);
        Self {
            deadline_ms,
            now: Box::new(now),
        }
    }

    /// The absolute deadline in clock milliseconds, fixed at construction.
    pub fn deadline_ms(&self) -> i64 {
        self.deadline_ms
    }

    /// Remaining time in milliseconds, mirroring `remainingMs()`:
    /// `(deadlineMs - now()).coerceAtLeast(0)`. Never negative.
    pub fn remaining_ms(&self) -> i64 {
        self.deadline_ms.wrapping_sub((self.now)()).max(0)
    }
}

impl std::fmt::Debug for SleepTimerDeadline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SleepTimerDeadline")
            .field("deadline_ms", &self.deadline_ms)
            .finish()
    }
}

/// Remaining output time in milliseconds under the given playback speed,
/// mirroring `desktopRemainingOutputMs`:
/// `((durationMs - positionMs).coerceAtLeast(0) / speed).toLong()`.
///
/// The division is f32 math like the Kotlin `Long / Float`; the result
/// truncates toward zero like Kotlin `Float.toLong()` (NaN maps to 0,
/// +/-infinity saturates to `i64::MIN`/`i64::MAX`, a zero speed therefore
/// yields `i64::MAX` for a positive remaining time).
pub fn remaining_output_ms(position_ms: i64, duration_ms: i64, speed: f32) -> i64 {
    let remaining_ms = duration_ms.wrapping_sub(position_ms).max(0);
    ((remaining_ms as f32) / speed) as i64
}

/// Per-sample core of the desktop `endOfSongSleepTimerProgress`, without the
/// Kotlin `Flow`/`combine`: returns the remaining output time (applying the
/// playback speed via [`remaining_output_ms`]) and the progress in `0..=1`,
/// which is `remaining / 60_000` clamped, or `1.0` when no positive duration
/// is known.
///
/// Mirrors `durationMs.takeIf { it > 0 }?.let { ... }` and
/// `remaining?.let { (it / 60_000f).coerceIn(0f, 1f) } ?: 1f`.
pub fn end_of_song_sleep_timer_progress(
    position_ms: i64,
    duration_ms: i64,
    speed: f32,
) -> (Option<i64>, f32) {
    let remaining = if duration_ms > 0 {
        Some(remaining_output_ms(position_ms, duration_ms, speed))
    } else {
        None
    };
    let progress = match remaining {
        Some(remaining_ms) => ((remaining_ms as f32) / (FADE_DURATION_MS as f32)).clamp(0.0, 1.0),
        None => 1.0,
    };
    (remaining, progress)
}

/// Remaining time of the current track in milliseconds, mirroring the
/// controller's `currentTrackRemainingMs()` and the progress collector of
/// `armStopAfterCurrentSong`: `None` when the duration is not positive,
/// otherwise `(duration - position).coerceAtLeast(0)`.
///
/// Unlike [`remaining_output_ms`] this does not apply the playback speed;
/// that asymmetry exists in the Kotlin original (see the module
/// documentation).
pub fn current_track_remaining_ms(position_ms: i64, duration_ms: i64) -> Option<i64> {
    if duration_ms <= 0 {
        return None;
    }
    Some(duration_ms.wrapping_sub(position_ms).max(0))
}

/// Fade-out gain state of the sleep timer, mirroring the controller's
/// `fadeDurationMs` and `appliedGain` fields with `updateFade`, `applyGain`
/// and the fade-related parts of `start()`, `armStopAfterCurrentSong()`,
/// `setFadeOutAvailable()` and `resetTimer()`.
///
/// Player side effects are not included: where Kotlin calls
/// `player.setSleepTimerGain(gain)`, the methods here return the gain to
/// apply. [`FadeOut::update`] and [`FadeOut::clear_gain`] return `None` where
/// Kotlin `applyGain` returns early because the gain is unchanged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FadeOut {
    fade_duration_ms: Option<i64>,
    applied_gain: f32,
}

impl Default for FadeOut {
    /// Fresh state: no fade duration, unity gain (Kotlin `appliedGain = 1f`,
    /// `fadeDurationMs = null`).
    fn default() -> Self {
        Self {
            fade_duration_ms: None,
            applied_gain: 1.0,
        }
    }
}

impl FadeOut {
    /// Creates a fresh fade-out state with unity gain and no fade duration.
    pub fn new() -> Self {
        Self::default()
    }

    /// The configured fade duration in milliseconds, `None` when unset.
    pub fn fade_duration_ms(&self) -> Option<i64> {
        self.fade_duration_ms
    }

    /// The last gain returned for application, `1.0` initially.
    pub fn applied_gain(&self) -> f32 {
        self.applied_gain
    }

    /// Sets the fade duration for a duration timer, mirroring `start()`:
    /// `fadeDurationMs = minOf(FADE_DURATION_MS, durationMs)`. Non-positive
    /// durations are ignored, like the early return of Kotlin `start()`.
    pub fn start_timer(&mut self, duration_ms: i64) {
        if duration_ms <= 0 {
            return;
        }
        self.fade_duration_ms = Some(duration_ms.min(FADE_DURATION_MS));
    }

    /// Sets the fade duration for stopping after the current song, mirroring
    /// `armStopAfterCurrentSong()`:
    /// `fadeDurationMs = remainingMs?.coerceIn(1, FADE_DURATION_MS)`.
    pub fn arm_for_track(&mut self, remaining_ms: Option<i64>) {
        self.fade_duration_ms = remaining_ms.map(|remaining| remaining.clamp(1, FADE_DURATION_MS));
    }

    /// Computes the gain for the current remaining time, mirroring
    /// `updateFade()` plus `applyGain()`.
    ///
    /// A missing fade duration is initialized from the first known remaining
    /// time, clamped into `1..=FADE_DURATION_MS` (Kotlin `updateFade`); the
    /// effective duration falls back to [`FADE_DURATION_MS`]. The gain is
    /// `remaining / fadeDuration` when `fade_out` is set and the remaining
    /// time is within the fade duration, otherwise `1.0`. Returns `Some(gain)`
    /// when the gain changed and must be applied to the player, `None` when
    /// it is unchanged (Kotlin `applyGain` returns early).
    pub fn update(&mut self, fade_out: bool, remaining_ms: Option<i64>) -> Option<f32> {
        self.fade_duration_ms = self
            .fade_duration_ms
            .or_else(|| remaining_ms.map(|remaining| remaining.clamp(1, FADE_DURATION_MS)));
        let fade_duration_ms = self.fade_duration_ms.unwrap_or(FADE_DURATION_MS);
        let gain = match remaining_ms {
            Some(remaining) if fade_out && remaining <= fade_duration_ms => {
                (remaining as f32) / (fade_duration_ms as f32)
            }
            _ => 1.0,
        };
        self.apply_gain(gain)
    }

    /// Resets the gain to `1.0`, mirroring `applyGain(1f)` in
    /// `setFadeOutAvailable(false)`. The fade duration is kept, like in
    /// Kotlin. Returns `Some(1.0)` when the gain changed, `None` otherwise.
    pub fn clear_gain(&mut self) -> Option<f32> {
        self.apply_gain(1.0)
    }

    /// Resets the fade state, mirroring the fade-related parts of
    /// `resetTimer()`: unity gain and no fade duration. Kotlin additionally
    /// calls `player.setSleepTimerGain(1f)` unconditionally; that side effect
    /// is a caller responsibility.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Mirrors `applyGain`: records and returns the gain when it changed.
    fn apply_gain(&mut self, gain: f32) -> Option<f32> {
        if self.applied_gain == gain {
            return None;
        }
        self.applied_gain = gain;
        Some(gain)
    }
}

/// Countdown phase of a duration timer, mirroring the local `phase(timeLeft)`
/// function of the desktop `SleepTimerDeadline.awaitExpiry` loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepTimerPhase {
    /// The timer expired (`timeLeft == 0`).
    Expired,
    /// The fade-out countdown is active and at most one minute is left.
    Fading,
    /// Plain countdown outside the fade window.
    Waiting,
}

/// Computes the countdown phase, mirroring `phase(timeLeft)` in
/// `awaitExpiry`: expired at exactly 0, fading when the fade countdown is
/// active and at most [`FADE_DURATION_MS`] remain, waiting otherwise.
pub fn sleep_timer_phase(time_left_ms: i64, fade_countdown: bool) -> SleepTimerPhase {
    if time_left_ms == 0 {
        SleepTimerPhase::Expired
    } else if fade_countdown && time_left_ms <= FADE_DURATION_MS {
        SleepTimerPhase::Fading
    } else {
        SleepTimerPhase::Waiting
    }
}

/// Gain applied by the desktop `awaitExpiry` loop while the fade countdown is
/// active: `(timeLeft / 60_000f).coerceIn(0f, 1f)`. Returns `None` when the
/// fade countdown is inactive, because Kotlin only calls `applyGain` in that
/// case.
pub fn deadline_fade_gain(time_left_ms: i64, fade_countdown: bool) -> Option<f32> {
    if fade_countdown {
        Some(((time_left_ms as f32) / (FADE_DURATION_MS as f32)).clamp(0.0, 1.0))
    } else {
        None
    }
}

/// Whether the queue-source title marks a recommended song, mirroring
/// `String?.isRecommendedQueueSource()` (including the legacy plain
/// `"Recommended"` title). Case-sensitive like the Kotlin string equality.
pub fn is_recommended_queue_source(source: Option<&str>) -> bool {
    source == Some(QUEUE_SOURCE_RECOMMENDED) || source == Some("Recommended")
}

/// Whether the queue-source title marks an auto-mix song, mirroring
/// `String?.isAutoMixQueueSource()`.
pub fn is_auto_mix_queue_source(source: Option<&str>) -> bool {
    source == Some(QUEUE_SOURCE_AUTO_MIX)
}

/// Whether the queue-source title is recommendation-generated, mirroring
/// `String?.isRecommendationGeneratedQueueSource()`: recommended or auto-mix.
pub fn is_recommendation_generated_queue_source(source: Option<&str>) -> bool {
    is_recommended_queue_source(source) || is_auto_mix_queue_source(source)
}

/// Whether the current song is the last one the user queued, mirroring
/// `MusicQueueState.isAtPlaylistEnd()`:
/// `!hasQueueContinuation && currentIndex in entries.indices &&
/// entries.subList(currentIndex + 1, entries.size).all {
/// it.song.queueSourceTitle.isRecommendationGeneratedQueueSource() }`.
///
/// Adapted signature (see the module documentation): instead of a
/// `MusicQueueState` with full song models, the function takes the
/// per-entry queue-source titles (Kotlin `entries.map { it.song.queueSourceTitle }`),
/// the current index (Kotlin `currentIndex`, sentinel `-1` mapped to `None`)
/// and the continuation flag (Kotlin `hasQueueContinuation`, `true` while a
/// playlist with unloaded pages can still grow). Only recommendation-generated
/// songs may follow the current one; songs added during playback move the end.
pub fn is_at_playlist_end(
    queue_source_titles: &[Option<&str>],
    current_index: Option<usize>,
    has_queue_continuation: bool,
) -> bool {
    if has_queue_continuation {
        return false;
    }
    let Some(index) = current_index else {
        return false;
    };
    if index >= queue_source_titles.len() {
        return false;
    }
    queue_source_titles[index + 1..]
        .iter()
        .all(|source| is_recommendation_generated_queue_source(*source))
}

/// Playback-resource data needed by [`is_live_for_sleep_timer`], reduced from
/// the Kotlin `PlaybackResource` to its `videoId` and `isLive` fields (the
/// model itself is not ported).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LivePlaybackResource<'a> {
    /// Mirroring `PlaybackResource.videoId`.
    pub video_id: &'a str,
    /// Mirroring `PlaybackResource.isLive`.
    pub is_live: bool,
}

/// Whether the current song is live for sleep-timer purposes, mirroring
/// `SongItem?.isLiveForSleepTimer(resource)`:
/// `resource?.takeIf { it.videoId == this?.id }?.isLive ?: (this?.isLive == true)`.
///
/// A resource whose `video_id` matches the song id wins in both directions
/// (a former live stream that became a recording is not live); any other
/// resource is ignored and the song's own live flag decides. Without a song
/// (`song_id` is `None`) the result is always `false`, like the Kotlin null
/// receiver; `song_is_live` is only consulted when `song_id` is `Some`.
pub fn is_live_for_sleep_timer(
    song_id: Option<&str>,
    song_is_live: bool,
    resource: Option<LivePlaybackResource<'_>>,
) -> bool {
    match resource {
        Some(resource) if Some(resource.video_id) == song_id => resource.is_live,
        _ => song_id.is_some() && song_is_live,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// Returns a manually advanced clock and its handle, for deadline tests.
    fn manual_clock(start_ms: i64) -> (Rc<Cell<i64>>, impl Fn() -> i64) {
        let now = Rc::new(Cell::new(start_ms));
        let clock = {
            let now = Rc::clone(&now);
            move || now.get()
        };
        (now, clock)
    }

    /// Builds a reduced playback resource for the live-check tests.
    fn resource(video_id: &str, is_live: bool) -> LivePlaybackResource<'_> {
        LivePlaybackResource { video_id, is_live }
    }

    #[test]
    fn sleep_timer_state_defaults_match_kotlin() {
        let state = SleepTimerState::default();
        assert!(!state.is_active);
        assert_eq!(state.remaining_ms, None);
        assert_eq!(state.total_duration_ms, None);
        assert!(!state.stop_after_current_song);
        assert!(!state.fade_out);
        assert!(!state.finish_current_song);
        // Kotlin default is true, not false.
        assert!(state.is_fade_out_available);
        assert!(!state.stop_at_end_of_playlist);
    }

    #[test]
    fn sleep_timer_defaults_match_kotlin() {
        let defaults = SleepTimerDefaults::default();
        assert_eq!(defaults.duration_minutes, 15);
        assert!(!defaults.finish_current_song);
        assert!(!defaults.fade_out);
        // 15 minutes in milliseconds, independently computed.
        assert_eq!(defaults.duration_ms(), 15 * 60 * 1000);
        assert_eq!(defaults.duration_ms(), 900_000);
    }

    #[test]
    fn deadline_counts_down_against_manual_clock() {
        let (now, clock) = manual_clock(1_000_000);
        let deadline = SleepTimerDeadline::new(15_000, clock);
        // Deadline fixed at construction: 1_000_000 + 15_000.
        assert_eq!(deadline.deadline_ms(), 1_015_000);
        assert_eq!(deadline.remaining_ms(), 15_000);
        now.set(1_004_000);
        assert_eq!(deadline.remaining_ms(), 11_000);
        now.set(1_014_999);
        assert_eq!(deadline.remaining_ms(), 1);
        now.set(1_015_000);
        assert_eq!(deadline.remaining_ms(), 0);
    }

    #[test]
    fn deadline_remaining_never_goes_negative() {
        let (now, clock) = manual_clock(0);
        let deadline = SleepTimerDeadline::new(5_000, clock);
        now.set(5_000);
        assert_eq!(deadline.remaining_ms(), 0);
        // Far past the deadline: Kotlin coerceAtLeast(0) clamps to zero.
        now.set(60_000);
        assert_eq!(deadline.remaining_ms(), 0);
        assert_eq!(deadline.deadline_ms(), 5_000);
    }

    #[test]
    fn deadline_uses_the_clock_value_at_construction() {
        // A constant clock keeps the remaining time constant; recomputing the
        // deadline from the clock on every call would break this.
        let deadline = SleepTimerDeadline::new(5_000, || 42_i64);
        assert_eq!(deadline.deadline_ms(), 5_042);
        assert_eq!(deadline.remaining_ms(), 5_000);
        assert_eq!(deadline.remaining_ms(), 5_000);
        // A later construction with an advanced clock gets a later deadline.
        let (now, clock) = manual_clock(2_000_000);
        let later = SleepTimerDeadline::new(10_000, clock);
        assert_eq!(later.deadline_ms(), 2_010_000);
        now.set(2_000_500);
        assert_eq!(later.remaining_ms(), 9_500);
    }

    #[test]
    fn remaining_output_ms_accounts_for_playback_speed() {
        // Reference values computed by hand: (duration - position) / speed.
        assert_eq!(remaining_output_ms(30_000, 180_000, 1.0), 150_000);
        assert_eq!(remaining_output_ms(30_000, 180_000, 2.0), 75_000);
        assert_eq!(remaining_output_ms(30_000, 180_000, 0.5), 300_000);
        // Position at or past the end clamps to zero (Kotlin coerceAtLeast(0)).
        assert_eq!(remaining_output_ms(180_000, 180_000, 1.0), 0);
        assert_eq!(remaining_output_ms(200_000, 180_000, 1.0), 0);
        // Kotlin Float.toLong() truncates toward zero: 10000/3 = 3333.33... -> 3333.
        assert_eq!(remaining_output_ms(0, 10_000, 3.0), 3333);
        // Zero speed divides by zero: +inf saturates to the max value in both
        // Kotlin Float.toLong() and Rust `as i64`.
        assert_eq!(remaining_output_ms(0, 10_000, 0.0), i64::MAX);
        // Negative speed yields a negative remaining time, like Kotlin.
        assert_eq!(remaining_output_ms(30_000, 180_000, -2.0), -75_000);
    }

    #[test]
    fn end_of_song_progress_combines_remaining_and_progress() {
        // No positive duration: no remaining time, progress defaults to 1.
        assert_eq!(end_of_song_sleep_timer_progress(0, 0, 1.0), (None, 1.0));
        assert_eq!(
            end_of_song_sleep_timer_progress(0, -5_000, 1.0),
            (None, 1.0)
        );
        // More than a minute left: progress clamps to 1 (120_000/60_000 = 2).
        assert_eq!(
            end_of_song_sleep_timer_progress(0, 120_000, 1.0),
            (Some(120_000), 1.0)
        );
        // Exactly one minute left: progress 1.
        assert_eq!(
            end_of_song_sleep_timer_progress(60_000, 120_000, 1.0),
            (Some(60_000), 1.0)
        );
        // 30 s left: progress 0.5 (30_000/60_000).
        assert_eq!(
            end_of_song_sleep_timer_progress(90_000, 120_000, 1.0),
            (Some(30_000), 0.5)
        );
        // At the end: remaining 0, progress 0.
        assert_eq!(
            end_of_song_sleep_timer_progress(120_000, 120_000, 1.0),
            (Some(0), 0.0)
        );
        // Double speed halves the remaining output time: 60 s of media become
        // 30 s of output, so the progress is 0.5 instead of 1.
        assert_eq!(
            end_of_song_sleep_timer_progress(60_000, 120_000, 2.0),
            (Some(30_000), 0.5)
        );
        // Half speed doubles it: 90 s of media become 180 s of output,
        // clamped to 1 (180_000/60_000 = 3).
        assert_eq!(
            end_of_song_sleep_timer_progress(30_000, 120_000, 0.5),
            (Some(180_000), 1.0)
        );
        // One second left: progress 1/60, compared against an f64 reference.
        let (remaining, progress) = end_of_song_sleep_timer_progress(119_000, 120_000, 1.0);
        assert_eq!(remaining, Some(1_000));
        assert!((f64::from(progress) - 1.0 / 60.0).abs() < 1e-6);
    }

    #[test]
    fn current_track_remaining_ignores_speed_like_the_controller() {
        assert_eq!(current_track_remaining_ms(30_000, 180_000), Some(150_000));
        assert_eq!(current_track_remaining_ms(180_000, 180_000), Some(0));
        assert_eq!(current_track_remaining_ms(200_000, 180_000), Some(0));
        // No positive duration: None, like currentTrackRemainingMs() and the
        // progress collector in armStopAfterCurrentSong.
        assert_eq!(current_track_remaining_ms(0, 0), None);
        assert_eq!(current_track_remaining_ms(0, -1), None);
    }

    #[test]
    fn fade_duration_rules_match_the_controller() {
        let mut fade = FadeOut::new();
        assert_eq!(fade.fade_duration_ms(), None);
        assert_eq!(fade.applied_gain(), 1.0);

        // start(): fadeDurationMs = minOf(FADE_DURATION_MS, durationMs).
        fade.start_timer(900_000);
        assert_eq!(fade.fade_duration_ms(), Some(60_000));
        fade.start_timer(30_000);
        assert_eq!(fade.fade_duration_ms(), Some(30_000));
        // Kotlin start() returns early for non-positive durations.
        fade.start_timer(0);
        assert_eq!(fade.fade_duration_ms(), Some(30_000));
        fade.start_timer(-5);
        assert_eq!(fade.fade_duration_ms(), Some(30_000));

        // armStopAfterCurrentSong(): remainingMs?.coerceIn(1, FADE_DURATION_MS).
        fade.arm_for_track(Some(180_000));
        assert_eq!(fade.fade_duration_ms(), Some(60_000));
        fade.arm_for_track(Some(500));
        assert_eq!(fade.fade_duration_ms(), Some(500));
        // coerceIn clamps a zero remaining time up to 1 ms.
        fade.arm_for_track(Some(0));
        assert_eq!(fade.fade_duration_ms(), Some(1));
        fade.arm_for_track(None);
        assert_eq!(fade.fade_duration_ms(), None);
    }

    #[test]
    fn fade_gain_ramps_down_over_the_fade_duration() {
        let mut fade = FadeOut::new();
        fade.start_timer(900_000); // fade duration 60_000 ms
                                   // Above the fade duration the gain stays at 1 and applyGain does not
                                   // reapply it (Kotlin applyGain returns early on an equal gain).
        assert_eq!(fade.update(true, Some(120_000)), None);
        // At the fade duration the gain is exactly 1 (60_000/60_000).
        assert_eq!(fade.update(true, Some(60_000)), None);
        // Halfway through the fade: gain 0.5.
        assert_eq!(fade.update(true, Some(30_000)), Some(0.5));
        assert_eq!(fade.applied_gain(), 0.5);
        // An unchanged gain is not reapplied.
        assert_eq!(fade.update(true, Some(30_000)), None);
        // Quarter and three quarters, independently computed.
        assert_eq!(fade.update(true, Some(15_000)), Some(0.25));
        assert_eq!(fade.update(true, Some(45_000)), Some(0.75));
        // At the deadline the gain reaches 0.
        assert_eq!(fade.update(true, Some(0)), Some(0.0));
        // Without fade-out the gain returns to 1 and stays there.
        assert_eq!(fade.update(false, Some(0)), Some(1.0));
        assert_eq!(fade.update(false, Some(30_000)), None);
        // Unknown remaining time also means gain 1 (already applied).
        assert_eq!(fade.update(true, None), None);
    }

    #[test]
    fn fade_duration_is_initialized_lazily_like_update_fade() {
        // Fresh state without start/arm: updateFade initializes the fade
        // duration from the first known remaining time, clamped to 1..=60_000.
        let mut fade = FadeOut::new();
        assert_eq!(fade.update(true, Some(120_000)), None);
        assert_eq!(fade.fade_duration_ms(), Some(60_000));
        assert_eq!(fade.update(true, Some(30_000)), Some(0.5));
        // A remaining time of 0 clamps the duration up to 1 ms; gain 0/1 = 0.
        let mut at_end = FadeOut::new();
        assert_eq!(at_end.update(true, Some(0)), Some(0.0));
        assert_eq!(at_end.fade_duration_ms(), Some(1));
        // Without any remaining time the duration stays unset and the gain 1.
        let mut unknown = FadeOut::new();
        assert_eq!(unknown.update(true, None), None);
        assert_eq!(unknown.fade_duration_ms(), None);
        // Once set, the duration is not re-initialized by later updates.
        let mut kept = FadeOut::new();
        kept.start_timer(30_000);
        assert!(kept.update(true, Some(10_000)).is_some());
        assert_eq!(kept.fade_duration_ms(), Some(30_000));
    }

    #[test]
    fn fade_reset_and_clear_gain_match_the_controller() {
        let mut fade = FadeOut::new();
        fade.start_timer(900_000);
        assert_eq!(fade.update(true, Some(30_000)), Some(0.5));
        // setFadeOutAvailable(false) applies gain 1 without touching the
        // fade duration.
        assert_eq!(fade.clear_gain(), Some(1.0));
        assert_eq!(fade.clear_gain(), None);
        assert_eq!(fade.fade_duration_ms(), Some(60_000));
        // resetTimer() clears both the gain and the fade duration.
        assert_eq!(fade.update(true, Some(30_000)), Some(0.5));
        fade.reset();
        assert_eq!(fade.applied_gain(), 1.0);
        assert_eq!(fade.fade_duration_ms(), None);
    }

    #[test]
    fn countdown_phase_matches_the_desktop_deadline() {
        // phase(timeLeft) in awaitExpiry: expired, fading, waiting.
        assert_eq!(sleep_timer_phase(0, false), SleepTimerPhase::Expired);
        assert_eq!(sleep_timer_phase(0, true), SleepTimerPhase::Expired);
        assert_eq!(sleep_timer_phase(60_000, true), SleepTimerPhase::Fading);
        assert_eq!(sleep_timer_phase(30_000, true), SleepTimerPhase::Fading);
        assert_eq!(sleep_timer_phase(60_001, true), SleepTimerPhase::Waiting);
        assert_eq!(sleep_timer_phase(900_000, true), SleepTimerPhase::Waiting);
        // Without the fade countdown the phase never becomes Fading.
        assert_eq!(sleep_timer_phase(30_000, false), SleepTimerPhase::Waiting);
        assert_eq!(sleep_timer_phase(60_000, false), SleepTimerPhase::Waiting);
    }

    #[test]
    fn deadline_fade_gain_ramps_over_one_minute() {
        // awaitExpiry applies (timeLeft / 60_000f).coerceIn(0f, 1f) only while
        // the fade countdown is active.
        assert_eq!(deadline_fade_gain(30_000, true), Some(0.5));
        assert_eq!(deadline_fade_gain(60_000, true), Some(1.0));
        assert_eq!(deadline_fade_gain(0, true), Some(0.0));
        // Above one minute the gain clamps to 1 (120_000/60_000 = 2).
        assert_eq!(deadline_fade_gain(120_000, true), Some(1.0));
        // Without the fade countdown no gain is applied at all.
        assert_eq!(deadline_fade_gain(30_000, false), None);
        assert_eq!(deadline_fade_gain(0, false), None);
    }

    #[test]
    fn queue_source_classification_matches_kotlin() {
        assert!(is_recommendation_generated_queue_source(Some(
            QUEUE_SOURCE_RECOMMENDED
        )));
        // Legacy plain title, like the Kotlin original.
        assert!(is_recommendation_generated_queue_source(Some(
            "Recommended"
        )));
        assert!(is_recommendation_generated_queue_source(Some(
            QUEUE_SOURCE_AUTO_MIX
        )));
        assert!(!is_recommendation_generated_queue_source(Some(
            QUEUE_SOURCE_ADDED_MANUALLY
        )));
        assert!(!is_recommendation_generated_queue_source(None));
        // Case-sensitive like the Kotlin string equality.
        assert!(!is_recommendation_generated_queue_source(Some(
            "recommended"
        )));
        assert!(is_recommended_queue_source(Some(QUEUE_SOURCE_RECOMMENDED)));
        assert!(is_recommended_queue_source(Some("Recommended")));
        assert!(!is_recommended_queue_source(Some(QUEUE_SOURCE_AUTO_MIX)));
        assert!(is_auto_mix_queue_source(Some(QUEUE_SOURCE_AUTO_MIX)));
        assert!(!is_auto_mix_queue_source(Some(QUEUE_SOURCE_RECOMMENDED)));
    }

    #[test]
    fn playlist_end_requires_no_continuation_and_only_recommendations_after() {
        let manual = Some(QUEUE_SOURCE_ADDED_MANUALLY);
        let recommended = Some(QUEUE_SOURCE_RECOMMENDED);
        let auto_mix = Some(QUEUE_SOURCE_AUTO_MIX);
        // Current song last, nothing follows: at the end.
        assert!(is_at_playlist_end(&[manual], Some(0), false));
        // Only recommendation-generated songs follow the current one.
        assert!(is_at_playlist_end(
            &[manual, recommended, auto_mix],
            Some(0),
            false
        ));
        assert!(is_at_playlist_end(
            &[manual, recommended, auto_mix],
            Some(1),
            false
        ));
        // A manually queued song after the current one moves the end.
        assert!(!is_at_playlist_end(
            &[manual, recommended, manual],
            Some(0),
            false
        ));
        // An unknown (null) queue source is not recommendation-generated.
        assert!(!is_at_playlist_end(&[manual, None], Some(0), false));
        // An unloaded playlist page (queue continuation) is not the end.
        assert!(!is_at_playlist_end(&[manual, recommended], Some(0), true));
        assert!(!is_at_playlist_end(
            &[manual, recommended, auto_mix],
            Some(2),
            true
        ));
        // No valid current index (Kotlin -1 or out of bounds): not at the end.
        assert!(!is_at_playlist_end(&[manual, recommended], None, false));
        assert!(!is_at_playlist_end(&[manual, recommended], Some(3), false));
        assert!(!is_at_playlist_end(&[], Some(0), false));
        assert!(!is_at_playlist_end(&[], None, false));
    }

    #[test]
    fn live_check_prefers_the_matching_playback_resource() {
        // A matching resource wins in both directions: a former live stream
        // that became a recording is not live, and a live resource overrides a
        // non-live queue entry.
        assert!(!is_live_for_sleep_timer(
            Some("a"),
            true,
            Some(resource("a", false))
        ));
        assert!(is_live_for_sleep_timer(
            Some("a"),
            false,
            Some(resource("a", true))
        ));
        // A resource for a different video does not match; the song decides.
        assert!(is_live_for_sleep_timer(
            Some("a"),
            true,
            Some(resource("b", false))
        ));
        assert!(!is_live_for_sleep_timer(
            Some("a"),
            false,
            Some(resource("b", true))
        ));
        // Without a resource the song's own live flag decides.
        assert!(is_live_for_sleep_timer(Some("a"), true, None));
        assert!(!is_live_for_sleep_timer(Some("a"), false, None));
        // No current song: never live (Kotlin `this?.isLive == true` on null),
        // even if a resource is present, because its videoId cannot match.
        assert!(!is_live_for_sleep_timer(None, false, None));
        assert!(!is_live_for_sleep_timer(
            None,
            true,
            Some(resource("a", true))
        ));
    }
}
