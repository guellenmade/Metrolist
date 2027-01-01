//! Audio decoder slice based on FFmpeg (`ffmpeg-next` 9.1), ported from the
//! Kotlin original's desktop playback stack.
//!
//! Sources:
//!
//! - `shared/src/desktopMain/kotlin/com/metrolist/shared/playback/ffmpeg/AudioDecoder.kt`,
//!   `FFmpegFrameGrabber.kt` and `AudioPlayer.kt`: the semantic reference
//!   (open the input, decode the first audio stream, convert every frame to
//!   PCM and hand the samples to the audio output). Only the decode semantics
//!   are ported, not the JavaCPP frame-grabber machinery.
//! - the `ffmpeg-next` 9.1.0 crate sources (local cargo registry) for the
//!   demux/decode/resample API, and FFmpeg n9.1
//!   `libswresample/swresample_frame.c` for the exact `swr_convert_frame`
//!   semantics behind [`software::resampling::Context`] `run`/`flush`.
//! - fixtures in `shared/src/desktopTest/resources/ffmpeg/`, mirrored from
//!   the Kotlin original's desktop tests.
//! - `rust-app/DEPENDENCIES.md`: engine decision (ffmpeg-next, dynamically
//!   linked against the system FFmpeg).
//!
//! # Ported API
//!
//! - [`decode_audio_file`]: decodes a whole media file (or a local HLS
//!   playlist) into one [`DecodedAudio`] buffer of interleaved `f32` samples
//!   at the stream's native sample rate and channel count.
//! - [`DecodedAudio`]: the decoded buffer with `frames()` and `rms()` helpers.
//! - [`DecodeError`]: the error type.
//!
//! # Documented deviations from the Kotlin original
//!
//! - The Kotlin `AudioDecoder` streams frames into the player and can resample
//!   to a requested output format (`AudioOutputFormat`); this slice decodes a
//!   whole file into memory at the stream's native rate/channel count. Output
//!   format conversion and streaming playback are later slices.
//! - The Kotlin original targets S16 PCM for the AudioTrack output; this slice
//!   produces interleaved `f32` (the equalizer/crossfade DSP works on `f32`),
//!   converted from whatever sample format the decoder emits via libswresample
//!   at a 1:1 sample rate (format/planar conversion only, no resampling).
//! - Network options of `FFmpegFrameGrabber` (reconnect flags, timeouts,
//!   User-Agent/headers) are not ported: this slice opens local paths only.
//! - Video streams are ignored (the first audio stream is decoded), like
//!   `AudioDecoder` with `wantVideo = false`.
//! - `ffmpeg_next::init()` is optional with FFmpeg >= 5 (format/codec
//!   registration is automatic); it is still called once per process (error
//!   strings and device registration) via a `OnceLock`.
//! - `avcodec_receive_frame` errors are classified without a direct `libc`
//!   dependency: `Eof` and `Other { errno: EAGAIN }` (using the `EAGAIN`
//!   constant re-exported by `ffmpeg-next`) end the drain loop, every other
//!   error is returned as [`DecodeError::Decode`].
//! - The resampler is created from the first decoded frame and the stream is
//!   assumed to keep a constant sample format/rate/channel layout (a mid-stream
//!   change makes libswresample return `InputChanged`, mapped to
//!   [`DecodeError::Resample`]).
//! - Encoder delay/padding trimming is whatever libavformat/libavcodec do by
//!   default (skip-samples side data, edit lists) — the same behavior the
//!   ffmpeg CLI shows, which the tests compare against.

use std::fmt;
use std::path::Path;
use std::sync::OnceLock;

use ffmpeg_next as ffmpeg;
use ffmpeg_next::{codec, format, frame, media, software, ChannelLayout};

/// Decoded audio of one stream: interleaved `f32` samples at the stream's
/// native sample rate and channel count.
#[derive(Debug, Clone)]
pub struct DecodedAudio {
    /// Native sample rate of the stream in Hz.
    pub sample_rate: u32,
    /// Native channel count of the stream.
    pub channels: u16,
    /// Interleaved samples (`channels` values per sample frame).
    pub samples: Vec<f32>,
}

impl DecodedAudio {
    /// Number of sample frames (samples per channel).
    pub fn frames(&self) -> usize {
        if self.channels == 0 {
            0
        } else {
            self.samples.len() / usize::from(self.channels)
        }
    }

    /// Root mean square over all samples; 0.0 for an empty buffer.
    pub fn rms(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let energy: f64 = self
            .samples
            .iter()
            .map(|&sample| f64::from(sample) * f64::from(sample))
            .sum();
        (energy / self.samples.len() as f64).sqrt() as f32
    }
}

/// Why [`decode_audio_file`] failed.
#[derive(Debug)]
pub enum DecodeError {
    /// The path is not readable from the file system.
    Io(std::io::Error),
    /// Process-wide FFmpeg initialization failed.
    Init(ffmpeg::Error),
    /// The container could not be opened or probed.
    Demux(ffmpeg::Error),
    /// The container has no audio stream.
    NoAudioStream,
    /// The decoder could not be created or a packet/frame failed to decode.
    Decode(ffmpeg::Error),
    /// The sample-format conversion (libswresample) failed.
    Resample(ffmpeg::Error),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "cannot read input path: {error}"),
            Self::Init(error) => write!(f, "ffmpeg initialization failed: {error}"),
            Self::Demux(error) => write!(f, "cannot open media container: {error}"),
            Self::NoAudioStream => write!(f, "the container has no audio stream"),
            Self::Decode(error) => write!(f, "audio decoding failed: {error}"),
            Self::Resample(error) => write!(f, "sample format conversion failed: {error}"),
        }
    }
}

impl std::error::Error for DecodeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Init(error)
            | Self::Demux(error)
            | Self::Decode(error)
            | Self::Resample(error) => Some(error),
            Self::NoAudioStream => None,
        }
    }
}

/// Calls `ffmpeg_next::init()` once per process. With FFmpeg >= 5 this only
/// sets up error strings and registers devices; demuxers/codecs register
/// themselves automatically.
fn ensure_initialized() -> Result<(), DecodeError> {
    static INIT: OnceLock<Result<(), ffmpeg::Error>> = OnceLock::new();
    match INIT.get_or_init(ffmpeg::init) {
        Ok(()) => Ok(()),
        Err(error) => Err(DecodeError::Init(*error)),
    }
}

/// The channel layout of a decoded frame, falling back to the default layout
/// for its channel count when the decoder left it unspecified.
fn native_layout(decoded: &frame::Audio) -> ChannelLayout {
    let layout = decoded.channel_layout();
    if layout.is_empty() {
        ChannelLayout::default(i32::from(decoded.channels()))
    } else {
        layout
    }
}

/// Decodes the first audio stream of `path` completely into memory.
///
/// The samples are returned as interleaved `f32` at the stream's native sample
/// rate and channel count; the decoder's native sample format is converted
/// with libswresample (1:1 rate, so only format/planar conversion happens).
/// Local HLS playlists (`.m3u8` next to their segments) work as well.
pub fn decode_audio_file(path: &Path) -> Result<DecodedAudio, DecodeError> {
    ensure_initialized()?;
    std::fs::metadata(path).map_err(DecodeError::Io)?;

    let mut input = format::input(path).map_err(DecodeError::Demux)?;

    let (stream_index, decoder) = {
        let stream = input
            .streams()
            .find(|stream| stream.parameters().medium() == media::Type::Audio)
            .ok_or(DecodeError::NoAudioStream)?;
        let context =
            codec::Context::from_parameters(stream.parameters()).map_err(DecodeError::Decode)?;
        let decoder = context.decoder().audio().map_err(DecodeError::Decode)?;
        (stream.index(), decoder)
    };

    let mut state = DecodeState::new(decoder);
    let mut decoded = frame::Audio::empty();

    for (stream, packet) in input.packets() {
        if stream.index() != stream_index {
            continue;
        }
        state
            .decoder
            .send_packet(&packet)
            .map_err(DecodeError::Decode)?;
        state.receive_available(&mut decoded)?;
    }

    // Drain the decoder (null packet), then the resampler delay.
    match state.decoder.send_eof() {
        Ok(()) | Err(ffmpeg::Error::Eof) => {}
        Err(error) => return Err(DecodeError::Decode(error)),
    }
    state.receive_available(&mut decoded)?;
    state.flush_resampler()?;

    Ok(state.finish())
}

/// Mutable state of one decode run: the opened decoder, the lazily created
/// resampler and the collected samples.
struct DecodeState {
    decoder: codec::decoder::Audio,
    resampler: Option<software::resampling::Context>,
    sample_rate: u32,
    channels: u16,
    samples: Vec<f32>,
    /// Last conversion output frame, reused for the final resampler flush
    /// (its format/layout/rate must match the resampler configuration).
    last_converted: Option<frame::Audio>,
}

impl DecodeState {
    fn new(decoder: codec::decoder::Audio) -> Self {
        Self {
            sample_rate: decoder.rate(),
            channels: decoder.channels(),
            decoder,
            resampler: None,
            samples: Vec::new(),
            last_converted: None,
        }
    }

    /// Receives and converts every frame the decoder currently has; returns
    /// on `Eof`/`EAGAIN` (no frame available right now).
    fn receive_available(&mut self, decoded: &mut frame::Audio) -> Result<(), DecodeError> {
        loop {
            match self.decoder.receive_frame(decoded) {
                Ok(()) => self.convert_frame(decoded)?,
                Err(ffmpeg::Error::Eof) => return Ok(()),
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::error::EAGAIN => {
                    return Ok(());
                }
                Err(error) => return Err(DecodeError::Decode(error)),
            }
        }
    }

    /// Converts one decoded frame to interleaved `f32` and appends it.
    fn convert_frame(&mut self, decoded: &frame::Audio) -> Result<(), DecodeError> {
        if decoded.samples() == 0 {
            return Ok(());
        }
        if self.resampler.is_none() {
            self.open_resampler(decoded)?;
        }
        let mut converted = frame::Audio::empty();
        {
            let resampler = self
                .resampler
                .as_mut()
                .ok_or(DecodeError::Resample(ffmpeg::Error::Bug))?;
            resampler
                .run(decoded, &mut converted)
                .map_err(DecodeError::Resample)?;
        }
        self.collect(&converted);
        self.last_converted = Some(converted);
        Ok(())
    }

    /// Creates the resampler from the first decoded frame: native format to
    /// packed `f32` at the same rate and channel layout.
    fn open_resampler(&mut self, decoded: &frame::Audio) -> Result<(), DecodeError> {
        let rate = decoded.rate();
        let channels = decoded.channels();
        if rate == 0 || channels == 0 {
            return Err(DecodeError::Decode(ffmpeg::Error::InvalidData));
        }
        let layout = native_layout(decoded);
        self.sample_rate = rate;
        self.channels = channels;
        self.resampler = Some(
            software::resampling::Context::get(
                decoded.format(),
                layout,
                rate,
                format::Sample::F32(format::sample::Type::Packed),
                layout,
                rate,
            )
            .map_err(DecodeError::Resample)?,
        );
        Ok(())
    }

    /// Appends the packed `f32` plane of a converted frame to the sample buffer.
    fn collect(&mut self, converted: &frame::Audio) {
        let count = converted.samples() * usize::from(self.channels);
        if count == 0 {
            return;
        }
        let plane = converted.plane::<f32>(0);
        let count = count.min(plane.len());
        self.samples.extend_from_slice(&plane[..count]);
    }

    /// Drains the resampler's internal delay into the sample buffer. Reuses
    /// the last conversion output frame because `swr_convert_frame` validates
    /// the output frame's format/layout/rate against the resampler
    /// configuration.
    fn flush_resampler(&mut self) -> Result<(), DecodeError> {
        let Some(mut resampler) = self.resampler.take() else {
            return Ok(());
        };
        let Some(mut converted) = self.last_converted.take() else {
            return Ok(());
        };
        loop {
            match resampler.flush(&mut converted) {
                Ok(None) => break,
                Ok(Some(_)) => {
                    let before = self.samples.len();
                    self.collect(&converted);
                    if self.samples.len() == before {
                        // Delay was reported but nothing was produced; stop
                        // instead of looping forever. Cannot happen for the
                        // 1:1 conversions this slice performs.
                        break;
                    }
                }
                Err(error) => return Err(DecodeError::Resample(error)),
            }
        }
        Ok(())
    }

    fn finish(self) -> DecodedAudio {
        DecodedAudio {
            sample_rate: self.sample_rate,
            channels: self.channels,
            samples: self.samples,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::process::Command;

    use super::*;

    /// Reads a fixture of the Kotlin original's desktop tests.
    fn fixture(name: &str) -> PathBuf {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../shared/src/desktopTest/resources/ffmpeg/"
        );
        PathBuf::from(format!("{dir}{name}"))
    }

    /// Checks the basic "real audio" properties: non-empty, finite, audible.
    fn assert_audible(audio: &DecodedAudio) {
        assert!(!audio.samples.is_empty(), "no samples decoded");
        assert!(
            audio.samples.iter().all(|sample| sample.is_finite()),
            "decoded samples contain non-finite values"
        );
        assert!(
            audio.rms() > 0.001,
            "decoded audio is silent (rms = {})",
            audio.rms()
        );
    }

    #[test]
    fn decodes_aac_fixture() {
        let audio = decode_audio_file(&fixture("aac-140.m4a")).expect("aac fixture must decode");
        assert_eq!(audio.sample_rate, 44_100);
        assert_eq!(audio.channels, 2);
        // 2.0 s according to ffprobe; measured on FFmpeg n9.1 the decode is
        // exactly 88200 frames per channel, encoder delay/padding may shift
        // the exact frame count on other versions, hence the 5% tolerance.
        let expected = 2.0 * 44_100.0;
        let frames = audio.frames() as f64;
        assert!(
            (frames - expected).abs() <= expected * 0.05,
            "expected about {expected} frames per channel, got {frames}"
        );
        assert_audible(&audio);
    }

    #[test]
    fn decodes_opus_fixture() {
        let audio = decode_audio_file(&fixture("opus-251.webm")).expect("opus fixture must decode");
        assert_eq!(audio.sample_rate, 48_000);
        assert_eq!(audio.channels, 2);
        // ffprobe reports no container duration; measured on FFmpeg n9.1 the
        // decode is exactly 96000 frames per channel (2.0 s).
        let expected = 2.0 * 48_000.0;
        let frames = audio.frames() as f64;
        assert!(
            (frames - expected).abs() <= expected * 0.05,
            "expected about {expected} frames per channel, got {frames}"
        );
        assert_audible(&audio);
    }

    /// Cross-checks the decoder against the ffmpeg CLI (`pcm_f32le` output of
    /// the same fixture, written to the temp directory, never into the repo).
    /// Both sides use the same libavcodec/libswresample; measured on the
    /// development machine (FFmpeg n9.1) the output is bit-exact (0 differing
    /// samples, identical total of 176400 samples), so the tolerances below
    /// only absorb cross-version decoder/resampler drift.
    #[test]
    fn matches_ffmpeg_cli_reference() {
        let fixture = fixture("aac-140.m4a");
        let audio = decode_audio_file(&fixture).expect("aac fixture must decode");

        let reference_path = std::env::temp_dir().join(format!(
            "metrolist-decoder-reference-{}.f32",
            std::process::id()
        ));
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-i"])
            .arg(&fixture)
            .args(["-map", "0:a:0", "-f", "f32le", "-acodec", "pcm_f32le"])
            .arg(&reference_path)
            .status()
            .expect("ffmpeg CLI must be runnable");
        assert!(status.success(), "ffmpeg CLI reference decode failed");

        let bytes = std::fs::read(&reference_path).expect("reference file must exist");
        let _ = std::fs::remove_file(&reference_path);
        let reference: Vec<f32> = bytes
            .chunks_exact(4)
            .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
            .collect();
        assert!(!reference.is_empty(), "ffmpeg CLI produced no samples");

        let expected = reference.len();
        let actual = audio.samples.len();
        // Measured difference on FFmpeg n9.1: 0 samples.
        let count_tolerance = 2048_usize;
        assert!(
            actual.abs_diff(expected) <= count_tolerance,
            "sample count differs: decoder {actual} vs ffmpeg CLI {expected} (tolerance {count_tolerance})"
        );

        let compared = actual.min(expected).min(1000);
        let max_diff = (0..compared)
            .map(|index| (audio.samples[index] - reference[index]).abs())
            .fold(0.0_f32, f32::max);
        // Measured max abs diff on FFmpeg n9.1: 0.0 (bit-exact).
        assert!(
            max_diff <= 1e-3,
            "first {compared} samples differ too much from the ffmpeg CLI reference (max abs diff {max_diff})"
        );
    }

    #[test]
    fn missing_file_is_an_io_error() {
        let missing = std::env::temp_dir().join("metrolist-decoder-definitely-missing-file.wav");
        let _ = std::fs::remove_file(&missing);
        match decode_audio_file(&missing) {
            Err(DecodeError::Io(_)) => {}
            other => panic!("expected an Io error, got {other:?}"),
        }
    }

    #[test]
    fn non_media_file_is_a_demux_error() {
        let path = std::env::temp_dir().join(format!(
            "metrolist-decoder-not-media-{}.txt",
            std::process::id()
        ));
        std::fs::write(&path, b"this is not a media file\n").expect("temp file must be writable");
        let result = decode_audio_file(&path);
        let _ = std::fs::remove_file(&path);
        match result {
            Err(DecodeError::Demux(_)) => {}
            other => panic!("expected a Demux error, got {other:?}"),
        }
    }

    /// HLS parity demo: the playlist fixture demuxes/decodes across its three
    /// `.ts` segments (resolved relative to the playlist, like the CLI).
    #[test]
    fn decodes_hls_playlist_fixture() {
        let audio = decode_audio_file(&fixture("hls.m3u8")).expect("hls playlist must decode");
        assert_eq!(audio.sample_rate, 44_100);
        assert_eq!(audio.channels, 2);
        // EXTINF durations: 1.021678 + 0.998456 + 0.023222 s; measured on
        // FFmpeg n9.1 the decode yields 90112 frames per channel.
        let expected = (1.021678_f64 + 0.998456 + 0.023222) * 44_100.0;
        let frames = audio.frames() as f64;
        assert!(
            (frames - expected).abs() <= expected * 0.05,
            "expected about {expected} frames per channel, got {frames}"
        );
        assert_audible(&audio);
    }
}
