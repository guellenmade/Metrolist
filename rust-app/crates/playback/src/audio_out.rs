//! Audio output slice based on `cpal` 0.18, the portable audio I/O layer
//! chosen for the rewrite (`rust-app/DEPENDENCIES.md`: cpal as the portable
//! basis, ALSA under Linux / WASAPI under Windows).
//!
//! Sources:
//!
//! - `shared/src/desktopMain/kotlin/com/metrolist/shared/playback/ffmpeg/AudioOutput.kt`,
//!   `AudioOutputDevices.kt` and `AudioPlayer.kt`: the semantic reference
//!   (enumerate output devices, open a sink on the default/chosen device,
//!   hand it PCM buffers, start/stop/drain it). Only the output semantics
//!   are ported, not the JavaSound/`PipeWire`-JNA machinery.
//! - the `cpal` 0.18.2 crate sources (local cargo registry) for the
//!   host/device/stream API actually used here: `default_host`,
//!   `HostTrait::output_devices`/`default_output_device`,
//!   `DeviceTrait::supported_output_configs`/`build_output_stream`,
//!   `StreamTrait::play`, `SupportedStreamConfigRange` and `SampleFormat`.
//! - `rust-app/DEPENDENCIES.md`: the documented engine decision.
//!
//! # Ported API
//!
//! - [`list_output_devices`]: enumerates the output devices of the default
//!   host with their supported stream configurations.
//! - [`choose_output_config`]: pure, hardware-independent negotiation
//!   between a source format (channels + sample rate) and a list of
//!   supported [`ConfigRange`]s.
//! - [`play_buffer`]: plays one interleaved `f32` buffer exactly once on
//!   the default output device, returning a [`PlaybackHandle`] to wait for
//!   completion or to stop early.
//! - [`AudioOutError`]: the error type.
//!
//! # Documented deviations from the Kotlin original
//!
//! - The original enumerates `PipeWire` nodes on Linux via JNA and
//!   JavaSound mixers elsewhere, as a hot-plug flow; this slice enumerates
//!   once through the `cpal` default host (ALSA on Linux, WASAPI on
//!   Windows) and does not watch for device changes.
//! - The original opens a `SourceDataLine`, writes byte buffers in a loop
//!   and drains it explicitly; this slice builds a `cpal` pull-callback
//!   stream fed from a shared position counter that plays the buffer
//!   exactly once.
//! - No resampling: when the negotiated sample rate differs from the source
//!   rate, the samples are played at the negotiated rate as-is
//!   (pitch/tempo shift). Resampling is a later slice; the decoder emits
//!   native-rate `f32` and the negotiation prefers the exact rate whenever
//!   one is supported.
//! - The channel count always matches the source (the negotiation filters
//!   on it); automatic mono-to-stereo expansion like JavaSound's line
//!   conversion is not ported.
//! - Only the sample formats `F32`, `F64`, `I32`, `I16` and `U16` are
//!   negotiated; every other `cpal` format (8/24/64-bit integer, DSD) is
//!   skipped during enumeration.
//! - The original targets S16 PCM output; `f32` stays the internal format
//!   here and is converted to the negotiated stream format at the edge.
//! - Live playback is not covered by the automated tests (the live test is
//!   ignored because it makes an audible sound); negotiation, sample
//!   conversion and enumeration are tested without audio hardware.

use std::cmp::Reverse;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

/// Upper bound for the backend-side stream construction in [`play_buffer`]
/// (not every backend honors it).
const STREAM_BUILD_TIMEOUT: Duration = Duration::from_secs(10);

/// Poll interval of the [`PlaybackHandle::wait_until_done`] condvar wait;
/// see there for why a timed wait is used instead of a plain `wait`.
const WAIT_POLL_INTERVAL: Duration = Duration::from_millis(50);

/// The sample format of an output stream, reduced to the formats this slice
/// can convert `f32` samples into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleFormatInfo {
    /// 32-bit float, valid range -1.0..=1.0.
    F32,
    /// 64-bit float, valid range -1.0..=1.0.
    F64,
    /// Signed 16-bit PCM, origin at 0.
    I16,
    /// Signed 32-bit PCM, origin at 0.
    I32,
    /// Unsigned 16-bit PCM, origin at 32768.
    U16,
}

impl SampleFormatInfo {
    /// Preference rank used to break negotiation ties; lower is better.
    /// `F32` is preferred because it needs no quantization, unsigned formats
    /// rank last because of their offset origin.
    fn preference_rank(self) -> u8 {
        match self {
            Self::F32 => 0,
            Self::F64 => 1,
            Self::I32 => 2,
            Self::I16 => 3,
            Self::U16 => 4,
        }
    }
}

/// One supported output stream configuration of a device: a channel count,
/// an inclusive sample-rate range and a sample format. This is the
/// hardware-independent representation of `cpal::SupportedStreamConfigRange`
/// that keeps the negotiation logic testable without audio hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigRange {
    /// Channel count of the configuration.
    pub channels: u16,
    /// Lowest supported sample rate in Hz (inclusive).
    pub min_sample_rate: u32,
    /// Highest supported sample rate in Hz (inclusive).
    pub max_sample_rate: u32,
    /// Sample format of the configuration.
    pub sample_format: SampleFormatInfo,
}

/// The outcome of [`choose_output_config`]: the stream configuration to
/// open on the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChosenConfig {
    /// Negotiated sample rate in Hz.
    pub sample_rate: u32,
    /// Negotiated channel count (always equals the requested source
    /// channel count).
    pub channels: u16,
    /// Negotiated sample format.
    pub sample_format: SampleFormatInfo,
}

/// One output device with its supported stream configurations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputDeviceInfo {
    /// Human-readable device name as reported by the host.
    pub name: String,
    /// Whether this device is the host's default output device.
    pub is_default: bool,
    /// Supported output stream configurations; empty when the device only
    /// offers formats this slice does not handle.
    pub configs: Vec<ConfigRange>,
}

/// Why an audio-output operation failed.
#[derive(Debug)]
pub enum AudioOutError {
    /// The default host has no default output device.
    NoDevice,
    /// Enumerating the host's output devices failed.
    Enumeration(cpal::Error),
    /// No supported configuration matches the requested channels/rate.
    NoSupportedConfig,
    /// The sample buffer passed to [`play_buffer`] is invalid.
    InvalidBuffer(&'static str),
    /// Building the output stream on the device failed.
    BuildStream(cpal::Error),
    /// Starting the built stream failed.
    Play(cpal::Error),
    /// The stream reported an error while playing (e.g. the device was
    /// unplugged).
    StreamFailed(String),
}

impl fmt::Display for AudioOutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDevice => write!(f, "no default output device available"),
            Self::Enumeration(error) => write!(f, "cannot enumerate output devices: {error}"),
            Self::NoSupportedConfig => {
                write!(
                    f,
                    "no supported stream configuration matches the source format"
                )
            }
            Self::InvalidBuffer(reason) => write!(f, "invalid sample buffer: {reason}"),
            Self::BuildStream(error) => write!(f, "cannot build the output stream: {error}"),
            Self::Play(error) => write!(f, "cannot start the output stream: {error}"),
            Self::StreamFailed(message) => write!(f, "output stream failed: {message}"),
        }
    }
}

impl std::error::Error for AudioOutError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Enumeration(error) | Self::BuildStream(error) | Self::Play(error) => Some(error),
            Self::NoDevice
            | Self::NoSupportedConfig
            | Self::InvalidBuffer(_)
            | Self::StreamFailed(_) => None,
        }
    }
}

/// Chooses the output stream configuration for a source format from the
/// supported ranges of a device. Pure function: no audio hardware involved.
///
/// The negotiation rule (deterministic):
///
/// 1. Only ranges whose channel count equals `source_channels` are
///    candidates; if none remain, [`AudioOutError::NoSupportedConfig`] is
///    returned. Ranges with `min_sample_rate > max_sample_rate` are
///    ignored as invalid.
/// 2. Each candidate's effective rate is `source_sample_rate` clamped into
///    its `[min_sample_rate, max_sample_rate]` range; the distance is
///    `|effective rate - source rate|` (0 for an exact match).
/// 3. The candidate with the smallest distance wins: an exact rate first,
///    otherwise the nearest supported rate, whether above or below the
///    source rate.
/// 4. Ties are broken by sample-format preference (`F32` > `F64` > `I32` >
///    `I16` > `U16`), then by the higher effective rate, then by input
///    order.
pub fn choose_output_config(
    ranges: &[ConfigRange],
    source_channels: u16,
    source_sample_rate: u32,
) -> Result<ChosenConfig, AudioOutError> {
    ranges
        .iter()
        .filter(|range| range.channels == source_channels)
        .filter(|range| range.min_sample_rate <= range.max_sample_rate)
        .map(|range| {
            let rate = source_sample_rate.clamp(range.min_sample_rate, range.max_sample_rate);
            (range, rate, rate.abs_diff(source_sample_rate))
        })
        .min_by_key(|(range, rate, distance)| {
            (
                *distance,
                range.sample_format.preference_rank(),
                Reverse(*rate),
            )
        })
        .map(|(range, rate, _)| ChosenConfig {
            sample_rate: rate,
            channels: range.channels,
            sample_format: range.sample_format,
        })
        .ok_or(AudioOutError::NoSupportedConfig)
}

/// Lists the output devices of the default host (`cpal::default_host()`:
/// ALSA on Linux, WASAPI on Windows) with their supported output stream
/// configurations.
///
/// Devices that disappear mid-enumeration or whose configurations cannot be
/// listed are skipped instead of failing the whole enumeration. An empty
/// list is a valid result (a machine without audio output).
pub fn list_output_devices() -> Result<Vec<OutputDeviceInfo>, AudioOutError> {
    let host = cpal::default_host();
    let default_device = host.default_output_device();
    let devices = host.output_devices().map_err(AudioOutError::Enumeration)?;

    let mut infos = Vec::new();
    for device in devices {
        let Ok(configs) = device.supported_output_configs() else {
            continue;
        };
        infos.push(OutputDeviceInfo {
            name: device.to_string(),
            is_default: default_device.as_ref() == Some(&device),
            configs: configs.filter_map(config_range_from_cpal).collect(),
        });
    }
    Ok(infos)
}

/// Maps a cpal config range to this slice's representation; returns `None`
/// for sample formats this slice does not convert to.
fn config_range_from_cpal(range: cpal::SupportedStreamConfigRange) -> Option<ConfigRange> {
    Some(ConfigRange {
        channels: range.channels(),
        min_sample_rate: range.min_sample_rate(),
        max_sample_rate: range.max_sample_rate(),
        sample_format: sample_format_info_from_cpal(range.sample_format())?,
    })
}

/// Maps a cpal sample format to this slice's representation; `None` for
/// formats without a conversion (8/24/64-bit integer, DSD, ...). The
/// wildcard arm also covers future formats (`SampleFormat` is
/// non-exhaustive).
fn sample_format_info_from_cpal(format: cpal::SampleFormat) -> Option<SampleFormatInfo> {
    match format {
        cpal::SampleFormat::F32 => Some(SampleFormatInfo::F32),
        cpal::SampleFormat::F64 => Some(SampleFormatInfo::F64),
        cpal::SampleFormat::I16 => Some(SampleFormatInfo::I16),
        cpal::SampleFormat::I32 => Some(SampleFormatInfo::I32),
        cpal::SampleFormat::U16 => Some(SampleFormatInfo::U16),
        _ => None,
    }
}

/// State shared between the stream callbacks and the [`PlaybackHandle`].
/// The data callback only touches atomics (plus a condvar notification) so
/// it never blocks on a lock held by the waiting thread.
struct PlaybackShared {
    /// Index of the next sample frame to hand to the device.
    position: AtomicUsize,
    /// Total number of sample frames in the buffer.
    total_frames: usize,
    /// Set once the buffer has been played out, stopped or failed.
    finished: AtomicBool,
    /// Set by [`PlaybackHandle::stop`].
    stop_requested: AtomicBool,
    /// First error reported by the stream's error callback.
    error: Mutex<Option<String>>,
    /// Lock paired with `condvar`, taken by the waiting thread only.
    lock: Mutex<()>,
    /// Notified when `finished` flips to true.
    condvar: Condvar,
}

impl PlaybackShared {
    fn new(total_frames: usize) -> Self {
        Self {
            position: AtomicUsize::new(0),
            total_frames,
            finished: AtomicBool::new(false),
            stop_requested: AtomicBool::new(false),
            error: Mutex::new(None),
            lock: Mutex::new(()),
            condvar: Condvar::new(),
        }
    }

    /// Marks playback as finished and wakes waiters (idempotent).
    fn mark_finished(&self) {
        if !self.finished.swap(true, Ordering::AcqRel) {
            self.condvar.notify_all();
        }
    }

    /// Records a stream error and marks playback as finished.
    fn fail(&self, message: String) {
        *self.error.lock().unwrap_or_else(PoisonError::into_inner) = Some(message);
        self.mark_finished();
    }
}

/// Fills one output callback buffer from `source`, starting at the shared
/// position. Samples beyond the end of the source buffer are left
/// untouched — cpal pre-fills the callback buffer with silence. Marks the
/// shared state finished once the last frame has been handed over or a stop
/// was requested.
fn fill_output_buffer<T: Copy>(
    data: &mut [T],
    source: &[T],
    channels: usize,
    shared: &PlaybackShared,
) {
    if shared.stop_requested.load(Ordering::Relaxed) {
        shared.mark_finished();
        return;
    }
    let buffer_frames = data.len() / channels;
    let position = shared.position.load(Ordering::Relaxed);
    let frames = shared
        .total_frames
        .saturating_sub(position)
        .min(buffer_frames);
    if frames > 0 {
        let start = position * channels;
        data[..frames * channels].copy_from_slice(&source[start..start + frames * channels]);
        shared.position.store(position + frames, Ordering::Relaxed);
    }
    if position + frames >= shared.total_frames {
        shared.mark_finished();
    }
}

/// Builds the output stream for one sample format, with the whole source
/// buffer pre-converted to `T` so the data callback only copies samples.
fn build_typed_stream<T: cpal::SizedSample + Send + 'static>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    samples: &[f32],
    shared: &Arc<PlaybackShared>,
    convert: fn(f32) -> T,
) -> Result<cpal::Stream, AudioOutError> {
    let converted: Vec<T> = samples.iter().map(|&sample| convert(sample)).collect();
    let channels = usize::from(config.channels);
    let data_shared = Arc::clone(shared);
    let data_callback = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        fill_output_buffer(data, &converted, channels, &data_shared);
    };
    let error_shared = Arc::clone(shared);
    let error_callback = move |error: cpal::Error| {
        error_shared.fail(format!("audio stream error: {error}"));
    };
    device
        .build_output_stream(
            *config,
            data_callback,
            error_callback,
            Some(STREAM_BUILD_TIMEOUT),
        )
        .map_err(AudioOutError::BuildStream)
}

/// Plays `samples` (interleaved `f32`, `channels` values per sample frame)
/// exactly once on the default output device of the default host.
///
/// The stream configuration is negotiated with [`choose_output_config`]
/// against the device's supported configurations: the exact channel count
/// and, when supported, the exact sample rate are preferred. The samples
/// are converted to the negotiated sample format before the stream is
/// built.
///
/// No resampling happens: when the negotiated rate differs from
/// `sample_rate`, the buffer is played at the negotiated rate as-is
/// (pitch/tempo shift) — resampling is a later slice.
///
/// Returns a [`PlaybackHandle`] once the stream is running.
pub fn play_buffer(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> Result<PlaybackHandle, AudioOutError> {
    if channels == 0 {
        return Err(AudioOutError::InvalidBuffer(
            "channel count must be non-zero",
        ));
    }
    if sample_rate == 0 {
        return Err(AudioOutError::InvalidBuffer("sample rate must be non-zero"));
    }
    if samples.is_empty() {
        return Err(AudioOutError::InvalidBuffer(
            "sample buffer must not be empty",
        ));
    }
    if samples.len() % usize::from(channels) != 0 {
        return Err(AudioOutError::InvalidBuffer(
            "sample buffer length must be a multiple of the channel count",
        ));
    }

    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or(AudioOutError::NoDevice)?;
    let ranges: Vec<ConfigRange> = device
        .supported_output_configs()
        .map_err(AudioOutError::Enumeration)?
        .filter_map(config_range_from_cpal)
        .collect();
    let chosen = choose_output_config(&ranges, channels, sample_rate)?;

    let config = cpal::StreamConfig {
        channels: chosen.channels,
        sample_rate: chosen.sample_rate,
        buffer_size: cpal::BufferSize::Default,
    };
    let total_frames = samples.len() / usize::from(chosen.channels);
    let shared = Arc::new(PlaybackShared::new(total_frames));

    let stream = match chosen.sample_format {
        SampleFormatInfo::F32 => {
            build_typed_stream::<f32>(&device, &config, samples, &shared, f32_to_f32)?
        }
        SampleFormatInfo::F64 => {
            build_typed_stream::<f64>(&device, &config, samples, &shared, f32_to_f64)?
        }
        SampleFormatInfo::I16 => {
            build_typed_stream::<i16>(&device, &config, samples, &shared, f32_to_i16)?
        }
        SampleFormatInfo::I32 => {
            build_typed_stream::<i32>(&device, &config, samples, &shared, f32_to_i32)?
        }
        SampleFormatInfo::U16 => {
            build_typed_stream::<u16>(&device, &config, samples, &shared, f32_to_u16)?
        }
    };
    stream.play().map_err(AudioOutError::Play)?;

    Ok(PlaybackHandle { stream, shared })
}

/// A buffer playing on the default output device. Dropping the handle
/// stops the stream; use [`wait_until_done`](Self::wait_until_done) to
/// block until the buffer has been played out, or [`stop`](Self::stop) to
/// end playback early.
pub struct PlaybackHandle {
    stream: cpal::Stream,
    shared: Arc<PlaybackShared>,
}

impl PlaybackHandle {
    /// Blocks until the buffer has been handed to the device completely or
    /// the stream failed, then stops the stream and returns the result.
    ///
    /// The wait uses a condvar with a poll interval: the audio callback
    /// marks completion without taking the mutex (it must not block on the
    /// waiting thread), so a completion notification can race past the flag
    /// check; the timed wait bounds that missed-wakeup window instead of
    /// busy-looping. There is no overall timeout — a stalled device blocks
    /// indefinitely.
    pub fn wait_until_done(self) -> Result<(), AudioOutError> {
        let PlaybackHandle { stream, shared } = self;
        let mut guard = shared.lock.lock().unwrap_or_else(PoisonError::into_inner);
        while !shared.finished.load(Ordering::Acquire) {
            let (new_guard, _) = shared
                .condvar
                .wait_timeout(guard, WAIT_POLL_INTERVAL)
                .unwrap_or_else(PoisonError::into_inner);
            guard = new_guard;
        }
        drop(guard);
        let error = shared
            .error
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        // Stops the audio thread before returning.
        drop(stream);
        match error {
            Some(message) => Err(AudioOutError::StreamFailed(message)),
            None => Ok(()),
        }
    }

    /// Stops playback immediately; the rest of the buffer is not played.
    pub fn stop(self) {
        let PlaybackHandle { stream, shared } = self;
        shared.stop_requested.store(true, Ordering::Relaxed);
        shared.mark_finished();
        // Dropping the stream stops the audio thread immediately.
        drop(stream);
    }
}

/// Clamps one `f32` sample to the unit interval; NaN becomes 0.0 (silence).
fn clamp_unit(sample: f32) -> f32 {
    if sample.is_nan() {
        0.0
    } else {
        sample.clamp(-1.0, 1.0)
    }
}

/// Converts one `f32` sample to the `f32` stream format (clamped to
/// -1.0..=1.0, NaN to 0.0).
fn f32_to_f32(sample: f32) -> f32 {
    clamp_unit(sample)
}

/// Converts one `f32` sample to the `f64` stream format (clamped to
/// -1.0..=1.0, NaN to 0.0).
fn f32_to_f64(sample: f32) -> f64 {
    f64::from(clamp_unit(sample))
}

/// Converts one `f32` sample to signed 16-bit PCM. The unit interval is
/// scaled by 32767.5 and rounded half away from zero, so -1.0 maps to
/// `i16::MIN` and +1.0 to `i16::MAX` (the saturating float-to-int cast
/// absorbs the half-step overshoot at +1.0); out-of-range input is
/// clipped to the rails, NaN to 0.
fn f32_to_i16(sample: f32) -> i16 {
    (f64::from(clamp_unit(sample)) * 32_767.5).round() as i16
}

/// Converts one `f32` sample to unsigned 16-bit PCM (origin 32768), using
/// the same scale/rounding as [`f32_to_i16`] shifted by the origin: -1.0
/// maps to 0, 0.0 to 32768, +1.0 to `u16::MAX`; out-of-range input is
/// clipped, NaN to the origin.
fn f32_to_u16(sample: f32) -> u16 {
    (f64::from(clamp_unit(sample)) * 32_767.5 + 32_767.5).round() as u16
}

/// Converts one `f32` sample to signed 32-bit PCM, analogously to
/// [`f32_to_i16`] with a scale of 2147483647.5.
fn f32_to_i32(sample: f32) -> i32 {
    (f64::from(clamp_unit(sample)) * 2_147_483_647.5).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(channels: u16, min_rate: u32, max_rate: u32, format: SampleFormatInfo) -> ConfigRange {
        ConfigRange {
            channels,
            min_sample_rate: min_rate,
            max_sample_rate: max_rate,
            sample_format: format,
        }
    }

    fn expected(rate: u32, channels: u16, format: SampleFormatInfo) -> ChosenConfig {
        ChosenConfig {
            sample_rate: rate,
            channels,
            sample_format: format,
        }
    }

    /// Asserts two floats are equal within a small epsilon (avoids direct
    /// float equality comparisons).
    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-12,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn negotiation_prefers_exact_rate_over_better_format() {
        let ranges = [
            range(2, 48_000, 48_000, SampleFormatInfo::F32),
            range(2, 44_100, 44_100, SampleFormatInfo::I16),
        ];
        let chosen = choose_output_config(&ranges, 2, 44_100).expect("a matching config exists");
        assert_eq!(chosen, expected(44_100, 2, SampleFormatInfo::I16));
    }

    #[test]
    fn negotiation_uses_exact_rate_inside_range() {
        let ranges = [range(2, 44_100, 48_000, SampleFormatInfo::F32)];
        let chosen = choose_output_config(&ranges, 2, 46_000).expect("a matching config exists");
        assert_eq!(chosen, expected(46_000, 2, SampleFormatInfo::F32));
    }

    #[test]
    fn negotiation_falls_back_to_nearest_higher_rate() {
        let ranges = [range(2, 48_000, 48_000, SampleFormatInfo::F32)];
        let chosen = choose_output_config(&ranges, 2, 44_100).expect("a matching config exists");
        assert_eq!(chosen, expected(48_000, 2, SampleFormatInfo::F32));
    }

    #[test]
    fn negotiation_falls_back_to_nearest_lower_rate() {
        let ranges = [range(2, 44_100, 44_100, SampleFormatInfo::F32)];
        let chosen = choose_output_config(&ranges, 2, 48_000).expect("a matching config exists");
        assert_eq!(chosen, expected(44_100, 2, SampleFormatInfo::F32));
    }

    #[test]
    fn negotiation_breaks_distance_ties_toward_higher_rate() {
        // Both rates are 1900 Hz away from the 46000 Hz source rate.
        let ranges = [
            range(2, 44_100, 44_100, SampleFormatInfo::F32),
            range(2, 47_900, 47_900, SampleFormatInfo::F32),
        ];
        let chosen = choose_output_config(&ranges, 2, 46_000).expect("a matching config exists");
        assert_eq!(chosen, expected(47_900, 2, SampleFormatInfo::F32));
    }

    #[test]
    fn negotiation_breaks_ties_by_format_preference() {
        // Same rate distance, same rate: f32 beats i16.
        let ranges = [
            range(2, 48_000, 48_000, SampleFormatInfo::I16),
            range(2, 48_000, 48_000, SampleFormatInfo::F32),
        ];
        let chosen = choose_output_config(&ranges, 2, 44_100).expect("a matching config exists");
        assert_eq!(chosen, expected(48_000, 2, SampleFormatInfo::F32));

        // Exact rate for both formats: f32 still wins.
        let chosen = choose_output_config(&ranges, 2, 48_000).expect("a matching config exists");
        assert_eq!(chosen, expected(48_000, 2, SampleFormatInfo::F32));
    }

    #[test]
    fn negotiation_rejects_channel_mismatch() {
        let ranges = [range(1, 44_100, 48_000, SampleFormatInfo::F32)];
        assert!(matches!(
            choose_output_config(&ranges, 2, 44_100),
            Err(AudioOutError::NoSupportedConfig)
        ));
    }

    #[test]
    fn negotiation_rejects_empty_list() {
        assert!(matches!(
            choose_output_config(&[], 2, 44_100),
            Err(AudioOutError::NoSupportedConfig)
        ));
    }

    #[test]
    fn negotiation_ignores_invalid_ranges() {
        let ranges = [
            range(2, 48_000, 44_100, SampleFormatInfo::F32), // min > max: invalid
            range(2, 44_100, 44_100, SampleFormatInfo::I16),
        ];
        let chosen = choose_output_config(&ranges, 2, 44_100).expect("a matching config exists");
        assert_eq!(chosen, expected(44_100, 2, SampleFormatInfo::I16));

        let only_invalid = [range(2, 48_000, 44_100, SampleFormatInfo::F32)];
        assert!(matches!(
            choose_output_config(&only_invalid, 2, 44_100),
            Err(AudioOutError::NoSupportedConfig)
        ));
    }

    #[test]
    fn converts_f32_to_i16_with_clipping_and_rounding() {
        assert_eq!(f32_to_i16(0.0), 0);
        assert_eq!(f32_to_i16(1.0), i16::MAX);
        assert_eq!(f32_to_i16(-1.0), i16::MIN);
        assert_eq!(f32_to_i16(0.5), 16_384);
        assert_eq!(f32_to_i16(-0.5), -16_384);
        assert_eq!(f32_to_i16(0.25), 8_192);
        // Clipping at the rails.
        assert_eq!(f32_to_i16(2.0), i16::MAX);
        assert_eq!(f32_to_i16(-2.0), i16::MIN);
        assert_eq!(f32_to_i16(f32::INFINITY), i16::MAX);
        assert_eq!(f32_to_i16(f32::NEG_INFINITY), i16::MIN);
        // NaN becomes silence.
        assert_eq!(f32_to_i16(f32::NAN), 0);
    }

    #[test]
    fn converts_f32_to_u16_with_clipping_and_rounding() {
        assert_eq!(f32_to_u16(-1.0), 0);
        assert_eq!(f32_to_u16(0.0), 32_768);
        assert_eq!(f32_to_u16(1.0), u16::MAX);
        assert_eq!(f32_to_u16(0.5), 49_151);
        assert_eq!(f32_to_u16(-0.5), 16_384);
        // Clipping at the rails.
        assert_eq!(f32_to_u16(2.0), u16::MAX);
        assert_eq!(f32_to_u16(-2.0), 0);
        // NaN becomes the origin (silence).
        assert_eq!(f32_to_u16(f32::NAN), 32_768);
    }

    #[test]
    fn converts_f32_to_i32_with_clipping_and_rounding() {
        assert_eq!(f32_to_i32(0.0), 0);
        assert_eq!(f32_to_i32(1.0), i32::MAX);
        assert_eq!(f32_to_i32(-1.0), i32::MIN);
        assert_eq!(f32_to_i32(0.5), 1_073_741_824);
        assert_eq!(f32_to_i32(2.0), i32::MAX);
        assert_eq!(f32_to_i32(-2.0), i32::MIN);
        assert_eq!(f32_to_i32(f32::NAN), 0);
    }

    #[test]
    fn converts_f32_to_float_formats_with_clamping() {
        assert_close(f64::from(f32_to_f32(0.25)), 0.25);
        assert_close(f64::from(f32_to_f32(2.0)), 1.0);
        assert_close(f64::from(f32_to_f32(-2.0)), -1.0);
        assert_close(f64::from(f32_to_f32(f32::NAN)), 0.0);
        assert_close(f32_to_f64(0.25), 0.25);
        assert_close(f32_to_f64(2.0), 1.0);
        assert_close(f32_to_f64(f32::NAN), 0.0);
    }

    #[test]
    fn output_buffer_is_filled_exactly_once() {
        let source: Vec<i16> = (1_i16..=8).collect(); // 4 stereo frames
        let shared = PlaybackShared::new(4);

        // Callback buffer larger than the source: the tail stays untouched
        // (cpal pre-fills it with silence).
        let mut data = [0_i16; 16];
        fill_output_buffer(&mut data, &source, 2, &shared);
        assert_eq!(&data[..8], &source[..]);
        assert_eq!(&data[8..], &[0; 8]);
        assert_eq!(shared.position.load(Ordering::Relaxed), 4);
        assert!(shared.finished.load(Ordering::Acquire));

        // A later callback copies nothing anymore.
        let mut later = [7_i16; 4];
        fill_output_buffer(&mut later, &source, 2, &shared);
        assert_eq!(later, [7; 4]);
    }

    #[test]
    fn output_buffer_spans_multiple_callbacks() {
        let source: Vec<i16> = (1_i16..=8).collect();
        let shared = PlaybackShared::new(4);

        let mut first = [0_i16; 4]; // 2 frames per callback
        fill_output_buffer(&mut first, &source, 2, &shared);
        assert_eq!(first, [1, 2, 3, 4]);
        assert!(!shared.finished.load(Ordering::Acquire));

        let mut second = [0_i16; 4];
        fill_output_buffer(&mut second, &source, 2, &shared);
        assert_eq!(second, [5, 6, 7, 8]);
        assert!(shared.finished.load(Ordering::Acquire));
    }

    #[test]
    fn stop_request_leaves_buffer_untouched_and_finishes() {
        let source: Vec<i16> = (1_i16..=8).collect();
        let shared = PlaybackShared::new(4);
        shared.stop_requested.store(true, Ordering::Relaxed);

        let mut data = [9_i16; 4];
        fill_output_buffer(&mut data, &source, 2, &shared);
        assert_eq!(data, [9; 4]); // untouched: the caller pre-fills silence
        assert_eq!(shared.position.load(Ordering::Relaxed), 0);
        assert!(shared.finished.load(Ordering::Acquire));
    }

    /// [`play_buffer`] validates its input before touching any audio
    /// hardware, so these cases are hardware-independent.
    #[test]
    fn play_buffer_rejects_invalid_buffers() {
        assert!(matches!(
            play_buffer(&[], 44_100, 2),
            Err(AudioOutError::InvalidBuffer(_))
        ));
        assert!(matches!(
            play_buffer(&[0.0; 4], 0, 2),
            Err(AudioOutError::InvalidBuffer(_))
        ));
        assert!(matches!(
            play_buffer(&[0.0; 4], 44_100, 0),
            Err(AudioOutError::InvalidBuffer(_))
        ));
        assert!(matches!(
            play_buffer(&[0.0; 3], 44_100, 2),
            Err(AudioOutError::InvalidBuffer(_))
        ));
    }

    /// Smoke test for [`list_output_devices`]: must not panic and must
    /// either return a valid list or a cleanly mapped error. This machine
    /// may have no output device at all — both outcomes are acceptable.
    #[test]
    fn lists_output_devices_without_panicking() {
        match list_output_devices() {
            Ok(devices) => {
                assert!(devices.iter().filter(|device| device.is_default).count() <= 1);
                for device in &devices {
                    for config in &device.configs {
                        assert!(
                            config.channels > 0,
                            "device {:?} reports 0 channels",
                            device.name
                        );
                        assert!(config.min_sample_rate > 0);
                        assert!(config.min_sample_rate <= config.max_sample_rate);
                    }
                }
            }
            Err(error) => assert!(matches!(error, AudioOutError::Enumeration(_))),
        }
    }

    /// Live playback smoke test: plays a 0.5 s 440 Hz sine (amplitude 0.1,
    /// stereo) on the default output device. It does not decode anything
    /// itself — the buffer is synthesized.
    ///
    /// **This test makes an audible sound on the machine it runs on.** It
    /// is ignored by default; run it manually and knowingly with
    /// `cargo test -- --ignored` (the ignore reason must live in this doc
    /// comment because `#[ignore = "reason"]` requires Rust 1.88, newer
    /// than the workspace MSRV 1.85).
    #[test]
    #[ignore]
    fn plays_sine_on_default_device() {
        const SAMPLE_RATE: u32 = 44_100;
        const CHANNELS: u16 = 2;
        const FREQUENCY: f64 = 440.0;
        const AMPLITUDE: f32 = 0.1;

        let frames = (SAMPLE_RATE / 2) as usize; // 0.5 s
        let samples: Vec<f32> = (0..frames)
            .map(|frame| {
                let phase =
                    2.0 * std::f64::consts::PI * FREQUENCY * frame as f64 / f64::from(SAMPLE_RATE);
                (f64::from(AMPLITUDE) * phase.sin()) as f32
            })
            .flat_map(|sample| [sample, sample])
            .collect();

        let handle = play_buffer(&samples, SAMPLE_RATE, CHANNELS)
            .expect("playback must start on the default output device");
        handle
            .wait_until_done()
            .expect("playback must finish without a stream error");
    }
}
