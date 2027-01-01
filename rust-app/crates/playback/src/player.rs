//! Pure DSP playback chain (decode -> equalizer -> output gain), ported from
//! the Kotlin original's desktop playback stack. The chain runs entirely on
//! sample buffers, so it is fully testable without audio hardware.
//!
//! Sources:
//!
//! - `shared/src/desktopMain/kotlin/com/metrolist/shared/playback/ffmpeg/AudioRenderer.kt`:
//!   the semantic reference for the equalizer stage (`equalizer.update(configuration.profile)`,
//!   then PCM processing with `configuration.preampDb` coerced to +/-12 dB as
//!   the output gain, followed by the equalizer's limiter).
//! - `shared/src/desktopMain/kotlin/com/metrolist/shared/playback/MusicPlayer.kt`
//!   (`outputGain`/`applyPlaybackGains`) and
//!   `shared/src/commonMain/kotlin/com/metrolist/shared/playback/Crossfade.kt`
//!   (`playbackOutputGain`): the output-gain stage (requested volume,
//!   sleep-timer gain, transition gain, normalization gain).
//! - fixtures in `shared/src/desktopTest/resources/ffmpeg/`, mirrored from
//!   the Kotlin original's desktop tests.
//!
//! # Ported API
//!
//! - [`PlaybackGains`]: the four gain factors of the output stage, with
//!   [`PlaybackGains::output_gain`] delegating to
//!   [`crate::crossfade::playback_output_gain`].
//! - [`process_buffer`]: the whole chain for an already decoded
//!   [`crate::decoder::DecodedAudio`] buffer: optional equalizer, then the
//!   output gain.
//! - [`process_file`]: convenience wrapper over
//!   [`crate::decoder::decode_audio_file`] + [`process_buffer`].
//! - [`PlayerError`]: the error type.
//!
//! # Documented deviations from the Kotlin original
//!
//! - The Kotlin desktop player applies `playbackOutputGain` through the audio
//!   output line volume (`AudioPlayer.setVolume`), not by scaling samples.
//!   This slice is a pure DSP chain without audio hardware, so it multiplies
//!   every sample by the gain after the equalizer; for a linear gain stage
//!   applied after the EQ this is equivalent.
//! - The Kotlin `AudioRenderer` keeps one `ParametricEqualizer` instance
//!   across buffers, so filter and limiter state persists across chunk
//!   boundaries. This slice creates a fresh equalizer per [`process_buffer`]
//!   call (state starts at zero at each buffer start), which is the correct
//!   semantics for one-shot whole-buffer processing; a streaming player
//!   should keep one instance and call `update`/`process_pcm_float` per
//!   chunk instead.
//! - The Kotlin desktop chain renders S16 PCM through `processPcm16`; this
//!   slice processes the decoder's interleaved `f32` output through
//!   `process_pcm_float`.
//! - `EqualizerConfiguration.preamp_db` is passed as the `output_gain_db`
//!   argument of `process_pcm_float` (like `AudioRenderer`'s `boostDb`): the
//!   equalizer clamps it to +/-12 dB and applies it before its limiter,
//!   while [`PlaybackGains::output_gain`] is multiplied on afterwards. The
//!   chain order is therefore: biquad filtering -> profile preamp ->
//!   configuration preamp (output gain) -> limiter -> output gain.
//! - `process_pcm_float`'s `count` parameter is a count of interleaved
//!   samples (not frames); this slice always passes the whole buffer length.
//! - The equalizer clamps its output to [-1.0, 1.0] (Kotlin behavior).
//!   Because `playback_output_gain` never exceeds 1.0, the final output of
//!   [`process_buffer`] stays within full scale whenever the input did.

use std::fmt;
use std::path::Path;

use crate::crossfade::playback_output_gain;
use crate::decoder::{decode_audio_file, DecodeError, DecodedAudio};
use crate::equalizer::{EqualizerConfiguration, EqualizerError, ParametricEqualizer};

/// The gain factors of the output stage, mirroring the inputs of the Kotlin
/// `playbackOutputGain` (`Crossfade.kt`): the requested volume, the
/// sleep-timer fade gain, the crossfade/transition gain and the track
/// normalization gain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaybackGains {
    /// Requested playback volume; clamped into `0.0..=1.0` by the output
    /// gain.
    pub volume: f32,
    /// Sleep-timer fade-out gain; clamped into `0.0..=1.0`.
    pub sleep_timer_gain: f32,
    /// Crossfade/transition gain; clamped into `0.0..=1.0`.
    pub transition_gain: f32,
    /// Track normalization gain (at least 0; volume times normalization is
    /// clamped to at most 1.0).
    pub normalization_gain: f32,
}

impl Default for PlaybackGains {
    /// All gains 1.0: the output stage leaves the signal unchanged.
    fn default() -> Self {
        Self {
            volume: 1.0,
            sleep_timer_gain: 1.0,
            transition_gain: 1.0,
            normalization_gain: 1.0,
        }
    }
}

impl PlaybackGains {
    /// The combined linear output gain, delegating to
    /// [`playback_output_gain`]: `volume` clamped into `0.0..=1.0` times the
    /// normalization gain (at least 0), clamped to at most 1.0, times the
    /// sleep-timer and transition gains clamped into `0.0..=1.0`. The result
    /// never exceeds 1.0 (but can be NaN, like the Kotlin original).
    pub fn output_gain(&self) -> f32 {
        playback_output_gain(
            self.volume,
            self.sleep_timer_gain,
            self.transition_gain,
            self.normalization_gain,
        )
    }
}

/// Why the playback chain failed.
#[derive(Debug)]
pub enum PlayerError {
    /// Decoding the input file failed (only returned by [`process_file`]).
    Decode(DecodeError),
    /// The equalizer could not be created for the buffer's sample rate or
    /// channel count (a [`DecodedAudio`] with rate 0 or 0 channels).
    Equalizer(EqualizerError),
}

impl fmt::Display for PlayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decode(error) => write!(f, "decoding the input failed: {error}"),
            Self::Equalizer(error) => write!(f, "cannot create the equalizer: {error}"),
        }
    }
}

impl std::error::Error for PlayerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Decode(error) => Some(error),
            Self::Equalizer(error) => Some(error),
        }
    }
}

/// Runs the pure DSP playback chain over an already decoded buffer:
/// (1) the optional equalizer, (2) the output gain.
///
/// The equalizer stage mirrors the Kotlin `AudioRenderer`: a fresh
/// [`ParametricEqualizer`] for the buffer's sample rate and channel count,
/// the configuration's profile applied via `update`, then `process_pcm_float`
/// over the whole interleaved buffer with `configuration.preamp_db` as the
/// output gain (clamped to +/-12 dB inside the equalizer and applied before
/// its limiter). The output gain [`PlaybackGains::output_gain`] is multiplied
/// onto every sample afterwards, so the order is always equalizer first,
/// gain second. The input buffer is left unmodified; the processed copy is
/// returned.
///
/// With `eq` = `None` and default gains the result is bit-exact identical to
/// the input (multiplication by 1.0 is exact in IEEE 754). Because
/// `playback_output_gain` never exceeds 1.0 and the equalizer clamps its
/// output to [-1.0, 1.0], the result stays within full scale whenever the
/// input did.
pub fn process_buffer(
    decoded: &DecodedAudio,
    eq: Option<&EqualizerConfiguration>,
    gains: &PlaybackGains,
) -> Result<Vec<f32>, PlayerError> {
    let mut samples = decoded.samples.clone();
    if let Some(configuration) = eq {
        let mut equalizer =
            ParametricEqualizer::new(decoded.sample_rate, usize::from(decoded.channels))
                .map_err(PlayerError::Equalizer)?;
        equalizer.update(configuration.profile.as_ref());
        let count = samples.len();
        equalizer.process_pcm_float(&mut samples, count, configuration.preamp_db);
    }
    let output_gain = gains.output_gain();
    for sample in &mut samples {
        *sample *= output_gain;
    }
    Ok(samples)
}

/// Convenience wrapper: decodes `path` with
/// [`crate::decoder::decode_audio_file`] and runs [`process_buffer`] over the
/// result. Decoder failures are returned as [`PlayerError::Decode`].
pub fn process_file(
    path: &Path,
    eq: Option<&EqualizerConfiguration>,
    gains: &PlaybackGains,
) -> Result<Vec<f32>, PlayerError> {
    let decoded = decode_audio_file(path).map_err(PlayerError::Decode)?;
    process_buffer(&decoded, eq, gains)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::equalizer::EqualizerPreset;

    /// Reads a fixture of the Kotlin original's desktop tests.
    fn fixture(name: &str) -> PathBuf {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../shared/src/desktopTest/resources/ffmpeg/"
        );
        PathBuf::from(format!("{dir}{name}"))
    }

    /// Root mean square over all samples; 0.0 for an empty buffer.
    fn rms(samples: &[f32]) -> f64 {
        if samples.is_empty() {
            return 0.0;
        }
        let energy: f64 = samples
            .iter()
            .map(|&sample| f64::from(sample) * f64::from(sample))
            .sum();
        (energy / samples.len() as f64).sqrt()
    }

    /// Largest absolute difference between two equally long sample buffers.
    fn max_abs_diff(a: &[f32], b: &[f32]) -> f32 {
        a.iter()
            .zip(b.iter())
            .map(|(&x, &y)| (x - y).abs())
            .fold(0.0_f32, f32::max)
    }

    /// The BASS factory preset as an equalizer configuration. Chosen because
    /// it has the strongest low-band boost of the 11 presets (+6 dB on the
    /// lowest band, +5/+4/+2 dB on the following ones), so its effect on real
    /// music is clearly measurable while remaining a realistic preset.
    fn bass_configuration() -> EqualizerConfiguration {
        EqualizerConfiguration {
            profile: Some(EqualizerPreset::Bass.profile("Bass")),
            preamp_db: 0.0,
        }
    }

    /// Decodes the AAC fixture used by the buffer tests.
    fn decode_aac() -> DecodedAudio {
        decode_audio_file(&fixture("aac-140.m4a")).expect("aac fixture must decode")
    }

    #[test]
    fn output_gain_delegates_to_the_crossfade_math() {
        assert_eq!(PlaybackGains::default().output_gain(), 1.0);
        let gains = PlaybackGains {
            volume: 0.8,
            sleep_timer_gain: 0.5,
            transition_gain: 0.25,
            normalization_gain: 1.0,
        };
        assert_eq!(
            gains.output_gain(),
            playback_output_gain(0.8, 0.5, 0.25, 1.0)
        );
    }

    /// eq=None with default gains must return the input unchanged. The output
    /// gain is exactly 1.0 and IEEE 754 multiplication by 1.0 is exact, so
    /// the comparison is bit-exact (not merely within a tolerance).
    #[test]
    fn identity_without_equalizer_is_bit_exact() {
        let decoded = decode_aac();
        let output =
            process_buffer(&decoded, None, &PlaybackGains::default()).expect("processing failed");
        assert_eq!(output.len(), decoded.samples.len());
        assert_eq!(output, decoded.samples);
        assert!(output.iter().all(|sample| sample.is_finite()));
    }

    #[test]
    fn output_gain_scales_the_rms_and_zero_volume_is_silent() {
        let decoded = decode_aac();
        let input_rms = rms(&decoded.samples);
        assert!(input_rms > 0.0, "fixture must be audible");

        // volume 0.5 is a power of two, so the per-sample multiplication is
        // exact and the RMS ratio must be 0.5 up to float accumulation error.
        let half = PlaybackGains {
            volume: 0.5,
            ..PlaybackGains::default()
        };
        let output = process_buffer(&decoded, None, &half).expect("processing failed");
        assert_eq!(output.len(), decoded.samples.len());
        let ratio = rms(&output) / input_rms;
        assert!(
            (ratio - 0.5).abs() <= 0.005,
            "expected half the input RMS (1% tolerance), got ratio {ratio}"
        );

        let muted = PlaybackGains {
            volume: 0.0,
            ..PlaybackGains::default()
        };
        let silent = process_buffer(&decoded, None, &muted).expect("processing failed");
        assert_eq!(silent.len(), decoded.samples.len());
        assert!(
            silent.iter().all(|&sample| sample == 0.0),
            "volume 0.0 must produce digital silence"
        );
    }

    #[test]
    fn bass_preset_changes_the_signal() {
        let decoded = decode_aac();
        let configuration = bass_configuration();
        let equalized = process_buffer(&decoded, Some(&configuration), &PlaybackGains::default())
            .expect("processing failed");
        let plain =
            process_buffer(&decoded, None, &PlaybackGains::default()).expect("processing failed");

        // eq=None vs eq=Some: only the equalized run may colour the signal.
        assert_eq!(plain, decoded.samples);
        assert_eq!(equalized.len(), decoded.samples.len());
        assert!(equalized.iter().all(|sample| sample.is_finite()));
        let max_diff = max_abs_diff(&equalized, &decoded.samples);
        // Measured on the development machine: max abs diff ~0.035.
        assert!(
            max_diff > 1e-3,
            "BASS preset barely changed the signal (max abs diff {max_diff})"
        );
    }

    /// The chain order is equalizer -> output gain: processing with gain g
    /// must equal unity-gain processing scaled by g afterwards. Verified on
    /// the real fixture (consistency) and on a synthetic full-scale buffer
    /// whose 12 dB configuration preamp drives the equalizer's limiter, which
    /// makes the order observable (a purely linear chain would commute with
    /// the gain and could not distinguish the orders).
    #[test]
    fn chain_order_is_equalizer_then_output_gain() {
        let decoded = decode_aac();
        let configuration = bass_configuration();
        let half = PlaybackGains {
            volume: 0.5,
            ..PlaybackGains::default()
        };

        let with_gain =
            process_buffer(&decoded, Some(&configuration), &half).expect("processing failed");
        let unity = process_buffer(&decoded, Some(&configuration), &PlaybackGains::default())
            .expect("processing failed");
        assert_eq!(with_gain.len(), unity.len());
        // Measured on the development machine: bit-exact (max abs diff 0.0);
        // the tolerance only absorbs hypothetical platform libm drift.
        for (&actual, &base) in with_gain.iter().zip(unity.iter()) {
            assert!(
                (actual - base * 0.5).abs() <= 1e-6,
                "gain-after-EQ mismatch: {actual} vs {} * 0.5",
                base
            );
        }

        // Synthetic hot buffer (interleaved stereo, +/-0.95 square wave).
        let hot = DecodedAudio {
            sample_rate: 44_100,
            channels: 2,
            samples: (0..4096)
                .flat_map(|frame| {
                    let sample = if frame % 2 == 0 { 0.95_f32 } else { -0.95_f32 };
                    [sample, sample]
                })
                .collect(),
        };
        let boosting = EqualizerConfiguration {
            profile: Some(EqualizerPreset::Bass.profile("Bass")),
            preamp_db: 12.0,
        };
        let forward = process_buffer(&hot, Some(&boosting), &half).expect("processing failed");

        // Reference for the documented order: equalizer first, then gain.
        let mut reference = hot.samples.clone();
        {
            let mut equalizer =
                ParametricEqualizer::new(hot.sample_rate, usize::from(hot.channels))
                    .expect("equalizer must be created");
            equalizer.update(boosting.profile.as_ref());
            let count = reference.len();
            equalizer.process_pcm_float(&mut reference, count, boosting.preamp_db);
        }
        for sample in &mut reference {
            *sample *= 0.5;
        }
        assert!(
            max_abs_diff(&forward, &reference) <= 1e-6,
            "process_buffer does not implement equalizer-then-gain"
        );

        // The reversed order (gain first, then equalizer) limits a quieter
        // signal and must differ measurably.
        let mut reversed = hot.samples.clone();
        for sample in &mut reversed {
            *sample *= 0.5;
        }
        {
            let mut equalizer =
                ParametricEqualizer::new(hot.sample_rate, usize::from(hot.channels))
                    .expect("equalizer must be created");
            equalizer.update(boosting.profile.as_ref());
            let count = reversed.len();
            equalizer.process_pcm_float(&mut reversed, count, boosting.preamp_db);
        }
        let order_diff = max_abs_diff(&forward, &reversed);
        // Measured on the development machine: max abs diff 0.5 (the forward
        // chain outputs +/-0.5, the reversed order +/-1.0).
        assert!(
            order_diff > 0.01,
            "chain order is not observable (max abs diff {order_diff})"
        );
    }

    #[test]
    fn process_file_decodes_and_processes_the_fixture() {
        let path = fixture("aac-140.m4a");
        let decoded = decode_audio_file(&path).expect("aac fixture must decode");
        let output =
            process_file(&path, None, &PlaybackGains::default()).expect("processing failed");
        assert_eq!(output, decoded.samples);
    }

    #[test]
    fn missing_file_is_an_error_not_a_panic() {
        let missing = std::env::temp_dir().join("metrolist-player-definitely-missing-file.m4a");
        let _ = std::fs::remove_file(&missing);
        match process_file(&missing, None, &PlaybackGains::default()) {
            Err(PlayerError::Decode(DecodeError::Io(_))) => {}
            other => panic!("expected a decode Io error, got {other:?}"),
        }
    }
}
