//! Bottom player bar glue: the first audible end-to-end path — the original's
//! AAC fixture through the ported chain (decoder → DSP chain → cpal output).
//!
//! Sound is produced **only on an explicit user click** on the play button;
//! nothing in this module plays audio on its own. The one-shot `play_buffer`
//! API has no pause; pause/seek/streaming come with the streaming player
//! slice. When the negotiated device rate differs from the source rate the
//! output pitch-shifts (documented `audio_out` limitation; resampling is a
//! later slice).

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};

use metrolist_playback::{
    decode_audio_file, play_buffer, process_buffer, AudioOutError, DecodeError, PlaybackGains,
    PlaybackHandle, PlayerError,
};
use slint::ComponentHandle;

use crate::AppWindow;

/// Player bar states mirrored to Slint (`player-state` property).
pub const STATE_IDLE: i32 = 0;
pub const STATE_LOADING: i32 = 1;
pub const STATE_PLAYING: i32 = 2;
pub const STATE_ERROR: i32 = 3;

/// Title shown for the demo track.
pub const DEMO_TRACK_TITLE: &str = "Demo track — aac-140.m4a (original fixture)";

/// Path of the demo fixture (the Kotlin original's desktop test resource,
/// read-only).
pub fn demo_fixture_path() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../shared/src/desktopTest/resources/ffmpeg/aac-140.m4a")
}

/// Failure of the demo playback path.
#[derive(Debug)]
pub enum PlayerBarError {
    Decode(DecodeError),
    Process(PlayerError),
    Output(AudioOutError),
}

impl std::fmt::Display for PlayerBarError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Decode(e) => write!(f, "decode failed: {e}"),
            Self::Process(e) => write!(f, "DSP chain failed: {e}"),
            Self::Output(e) => write!(f, "audio output failed: {e}"),
        }
    }
}

impl std::error::Error for PlayerBarError {}

impl From<DecodeError> for PlayerBarError {
    fn from(e: DecodeError) -> Self {
        Self::Decode(e)
    }
}

impl From<PlayerError> for PlayerBarError {
    fn from(e: PlayerError) -> Self {
        Self::Process(e)
    }
}

impl From<AudioOutError> for PlayerBarError {
    fn from(e: AudioOutError) -> Self {
        Self::Output(e)
    }
}

thread_local! {
    /// Handle of the currently playing buffer. UI-thread only (the stop
    /// button consumes it), so a `thread_local` avoids `Send` requirements
    /// on the underlying cpal stream.
    static CURRENT_PLAYBACK: RefCell<Option<PlaybackHandle>> = const { RefCell::new(None) };
}

/// Generation counter invalidating stale completion sleepers when a new
/// playback starts or playback is stopped.
static PLAYBACK_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Decodes the demo fixture and runs it through the DSP chain (no EQ, default
/// gains) on the calling thread. No audio output happens here.
fn load_demo_samples() -> Result<(Vec<f32>, u32, u16), PlayerBarError> {
    let decoded = decode_audio_file(&demo_fixture_path())?;
    let samples = process_buffer(&decoded, None, &PlaybackGains::default())?;
    Ok((samples, decoded.sample_rate, decoded.channels))
}

fn set_error(window: &AppWindow, error: PlayerBarError) {
    window.set_player_error_detail(error.to_string().into());
    window.set_player_state(STATE_ERROR);
}

/// Decodes the demo fixture on a background thread, then starts playback on
/// the event loop (stream creation happens on the UI thread). When the
/// one-shot buffer has finished, the bar returns to idle unless a newer
/// playback was started in the meantime (generation guard).
pub fn play_demo(window: &AppWindow) {
    stop_playback(window);
    let generation = PLAYBACK_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    window.set_player_error_detail("".into());
    window.set_player_track_title(DEMO_TRACK_TITLE.into());
    window.set_player_state(STATE_LOADING);
    let weak = window.as_weak();
    std::thread::spawn(move || {
        let result = load_demo_samples();
        let _ = weak.upgrade_in_event_loop(move |window| match result {
            Ok((samples, sample_rate, channels)) => {
                let duration_ms =
                    (samples.len() as u64 * 1000) / (sample_rate as u64 * channels as u64);
                match play_buffer(&samples, sample_rate, channels) {
                    Ok(handle) => {
                        CURRENT_PLAYBACK.with(|current| *current.borrow_mut() = Some(handle));
                        window.set_player_state(STATE_PLAYING);
                        // Return to idle once the one-shot buffer has played
                        // out (plus a small margin), unless a newer playback
                        // or a stop invalidated this generation.
                        let weak = window.as_weak();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(duration_ms + 250));
                            let _ = weak.upgrade_in_event_loop(move |window| {
                                if PLAYBACK_GENERATION.load(Ordering::SeqCst) == generation {
                                    CURRENT_PLAYBACK.with(|current| *current.borrow_mut() = None);
                                    window.set_player_state(STATE_IDLE);
                                }
                            });
                        });
                    }
                    Err(error) => set_error(&window, error.into()),
                }
            }
            Err(error) => set_error(&window, error),
        });
    });
}

/// Stops the current playback (if any) and returns the bar to idle.
/// Invalidates pending completion sleepers via the generation counter.
pub fn stop_playback(window: &AppWindow) {
    PLAYBACK_GENERATION.fetch_add(1, Ordering::SeqCst);
    CURRENT_PLAYBACK.with(|current| {
        if let Some(handle) = current.borrow_mut().take() {
            handle.stop();
        }
    });
    if window.get_player_state() == STATE_PLAYING || window.get_player_state() == STATE_LOADING {
        window.set_player_state(STATE_IDLE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_fixture_decodes_through_the_dsp_chain() {
        // No audio output in tests: decode + DSP chain only.
        let (samples, sample_rate, channels) = load_demo_samples().expect("demo chain decodes");
        assert_eq!(sample_rate, 44100);
        assert_eq!(channels, 2);
        assert!(!samples.is_empty());
        let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
        assert!(rms > 0.001, "demo track should not be silent, rms={rms}");
    }

    #[test]
    fn demo_fixture_path_points_into_the_original_resources() {
        let path = demo_fixture_path();
        assert!(path.ends_with("shared/src/desktopTest/resources/ffmpeg/aac-140.m4a"));
        assert!(path.exists(), "demo fixture must exist: {path:?}");
    }
}
