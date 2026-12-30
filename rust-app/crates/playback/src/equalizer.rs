//! Equalizer DSP and profile model, ported from the Kotlin original.
//!
//! Sources:
//!
//! - `shared/src/commonMain/kotlin/com/metrolist/shared/equalizer/ParametricEqualizer.kt`
//!   (RBJ biquad chain, preamp, limiter with peak hold, sustained-overload
//!   detection and release)
//! - `shared/src/commonMain/kotlin/com/metrolist/shared/equalizer/EqualizerProfiles.kt`
//!   (filter types, bands, profiles, gain rounding, band factory, presets and
//!   the AutoEq/Equalizer APO text parser)
//!
//! `AutoEqCatalog.kt` is not ported (see the deviations below).
//!
//! # Ported API
//!
//! - [`ParametricEqualizer`]: the DSP chain. `update` applies a profile,
//!   `process` filters single samples, `process_pcm16` and `process_pcm_float`
//!   filter interleaved buffers with output gain and limiter, and
//!   `response_db` evaluates the magnitude response.
//! - [`FilterType`], [`ParametricEqBand`], [`EqualizerProfile`] and
//!   [`EqualizerConfiguration`]: the profile model with `is_identity`,
//!   `supports_gain`, `with_adjusted_gain` (0.5 `dB` steps) and
//!   `with_adjusted_band`.
//! - [`create_equalizer_bands`]: the logarithmic band factory.
//! - [`EqualizerPreset`]: the 11 presets with their exact gain tables.
//! - [`parse_parametric_eq`]: the AutoEq/Equalizer APO text parser.
//!
//! # Documented deviations from the Kotlin original
//!
//! - Settings and kotlinx-serialization persistence is not ported: the whole
//!   `EqualizerProfiles` object (profile storage, activation, editing, band
//!   add/remove, migration, text import) depends on `Settings.shared`, JSON
//!   serialization, `Uuid` and `Clock`. Only the pure `presetProfile` factory
//!   is ported, as [`EqualizerPreset::profile`].
//! - `AutoEqCatalog.kt` is not ported: the catalog object needs a Ktor HTTP
//!   client and coroutines, `searchAutoEqModels` needs the platform-specific
//!   `normalizeForSearch` (Unicode decomposition via expect/actual), and the
//!   index parsing relies on Kotlin `Regex`. None of that is std-only
//!   portable, and the file has no Settings dependency either way.
//! - Kotlin `require` failures (constructor arguments, `responseDb` range,
//!   `createEqualizerBands` arguments, `withAdjustedBand` max frequency) and
//!   the band-index exception throw exceptions; the port returns
//!   [`EqualizerError`]. `parse_parametric_eq` returns `None` where Kotlin
//!   returns null.
//! - `update` compares profiles by value; Kotlin compares references with
//!   `!==`. Passing an equal but distinct profile instance therefore skips
//!   the reconfiguration (including the sustained-overload reset) that Kotlin
//!   would perform.
//! - Caller-controlled indices that crash in Kotlin are handled without
//!   panicking: `process` with `channel >= channel_count` returns the
//!   preamp-scaled input sample, and `process_pcm16`/`process_pcm_float`
//!   clamp `count` to the slice length.
//! - Rounding: `kotlin.math.round` (ties to even) maps to
//!   `f64::round_ties_even`; Kotlin `roundToInt` (ties towards positive
//!   infinity) maps to a local helper because `f64::round` rounds ties away
//!   from zero.
//! - Enum variants use Rust casing ([`FilterType::Pk`] for `PK`,
//!   [`EqualizerPreset::VShape`] for `V_SHAPE`); [`EqualizerPreset::kotlin_name`]
//!   exposes the original enum names.
//! - Kotlin default arguments become explicit parameters or constructors:
//!   [`ParametricEqBand::new`] uses q 1.41, [`FilterType::Pk`] and enabled,
//!   [`EqualizerProfile::new`] uses preamp 0.0, source/rig `unknown`,
//!   timestamp 0 and no output gain, [`ParametricEqualizer::new`] uses
//!   `sample_rate / 10` buffer frames, and callers pass `count` and
//!   `output_gain_db` explicitly.
//! - `parse_parametric_eq` splits on Unicode whitespace instead of the JVM
//!   regex `\s`, compares case-insensitively ASCII-only, parses floats with
//!   Rust syntax (no Java hex floats or type suffixes) and splits lines on
//!   `\n` and `\r` (a `\r\n` pair yields an extra empty line that is
//!   ignored). These only matter for exotic input.
//! - `f64::max`/`f64::min` ignore NaN where Kotlin's `maxOf`/`minOf` can
//!   propagate it; this only affects NaN audio samples.
//! - `response_db` can return infinite values at exactly 0 Hz or Nyquist
//!   (log10 of a zero numerator), exactly like the Kotlin original.

use std::f64::consts::PI;

/// Minimum output gain/preamp in `dB`, from `ParametricEqualizer.kt`.
pub const MIN_AUDIO_PREAMP_DB: f64 = -12.0;
/// Maximum output gain/preamp in `dB`, from `ParametricEqualizer.kt`.
pub const MAX_AUDIO_BOOST_DB: f64 = 12.0;
/// Maximum number of bands per profile, from `EqualizerProfiles.kt`.
pub const MAX_EQUALIZER_BANDS: usize = 20;
/// Minimum band gain in `dB`, from `EqualizerProfiles.kt`.
pub const MIN_EQUALIZER_BAND_GAIN_DB: f64 = -30.0;
/// Maximum band gain in `dB`, from `EqualizerProfiles.kt`.
pub const MAX_EQUALIZER_BAND_GAIN_DB: f64 = 30.0;
/// Minimum band frequency in Hz, from `EqualizerProfiles.kt`.
pub const MIN_EQUALIZER_FREQUENCY: f64 = 20.0;
/// Maximum band frequency in Hz, from `EqualizerProfiles.kt`.
pub const MAX_EQUALIZER_FREQUENCY: f64 = 20_000.0;

// Limiter constants, from the companion object of `ParametricEqualizer.kt`.
const LIMITER_CEILING: f64 = 0.98;
const SOFT_CLIP_THRESHOLD: f64 = 0.88;
const SUSTAIN_DETECTION_SECONDS: f64 = 0.005;
const SUSTAINED_OVERLOAD_RATIO: f64 = 0.1;
const PEAK_HOLD_SECONDS: f64 = 0.03;
const LIMITER_RELEASE_SECONDS: f64 = 0.10;
const LIMITER_STATE_EPSILON: f64 = 1e-9;

/// Failure modes of the ported API.
///
/// The Kotlin original throws `IllegalArgumentException` from `require`
/// (and an index exception for an invalid band index); the port returns this
/// error instead so that no non-test code can panic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EqualizerError {
    /// A precondition of the Kotlin original is violated; the message names
    /// the violated `require`.
    InvalidArgument(&'static str),
}

impl std::fmt::Display for EqualizerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidArgument(message) => write!(f, "invalid equalizer argument: {message}"),
        }
    }
}

impl std::error::Error for EqualizerError {}

/// Biquad filter type of a band, mirroring the Kotlin `FilterType` enum.
/// The variant names use Rust casing; see the module documentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterType {
    /// Peaking EQ (`PK` in Kotlin).
    Pk,
    /// Low shelf (`LSC` in Kotlin).
    Lsc,
    /// High shelf (`HSC` in Kotlin).
    Hsc,
    /// Low pass (`LPQ` in Kotlin).
    Lpq,
    /// High pass (`HPQ` in Kotlin).
    Hpq,
}

/// One parametric EQ band, mirroring the Kotlin `ParametricEqBand` data
/// class.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParametricEqBand {
    /// Centre frequency in Hz.
    pub frequency: f64,
    /// Gain in `dB`; ignored by the pass filters [`FilterType::Lpq`] and
    /// [`FilterType::Hpq`].
    pub gain: f64,
    /// Quality factor.
    pub q: f64,
    /// Filter type.
    pub filter_type: FilterType,
    /// Whether the band is active.
    pub enabled: bool,
}

impl ParametricEqBand {
    /// Default quality factor of the Kotlin constructor (`q = 1.41`).
    pub const DEFAULT_Q: f64 = 1.41;

    /// Creates a band with the Kotlin constructor defaults: q 1.41,
    /// [`FilterType::Pk`] and enabled.
    pub fn new(frequency: f64, gain: f64) -> Self {
        Self {
            frequency,
            gain,
            q: Self::DEFAULT_Q,
            filter_type: FilterType::Pk,
            enabled: true,
        }
    }

    /// Whether the filter type uses the gain, mirroring `supportsGain`
    /// (peaking and shelf filters only).
    pub fn supports_gain(&self) -> bool {
        matches!(
            self.filter_type,
            FilterType::Pk | FilterType::Lsc | FilterType::Hsc
        )
    }

    /// Returns a copy with the gain rounded to 0.5 `dB` steps and clamped to
    /// +/-30 `dB`, mirroring `withAdjustedGain`. Returns the band unchanged
    /// when the filter type does not support gain, the new gain is NaN or it
    /// equals the current gain. Ties round to even, like `kotlin.math.round`.
    pub fn with_adjusted_gain(&self, gain: f64) -> Self {
        if !self.supports_gain() || gain.is_nan() || gain == self.gain {
            return *self;
        }
        Self {
            gain: ((gain * 2.0).round_ties_even() / 2.0)
                .clamp(MIN_EQUALIZER_BAND_GAIN_DB, MAX_EQUALIZER_BAND_GAIN_DB),
            ..*self
        }
    }

    /// Whether the band does not colour the signal, mirroring `isIdentity`:
    /// disabled bands and zero-gain peaking/shelf bands (their numerator
    /// equals their denominator). Pass filters are never identity.
    pub fn is_identity(&self) -> bool {
        !self.enabled
            || (self.gain == 0.0
                && matches!(
                    self.filter_type,
                    FilterType::Pk | FilterType::Lsc | FilterType::Hsc
                ))
    }
}

/// An equalizer profile, mirroring the Kotlin `EqualizerProfile` data class.
/// Persistence (JSON, settings) is not ported; see the module documentation.
#[derive(Debug, Clone, PartialEq)]
pub struct EqualizerProfile {
    /// Stable identifier, e.g. `preset_flat` or `custom_<uuid>`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Bands in storage order (kept stable for per-band reset and the DSP
    /// filter history).
    pub bands: Vec<ParametricEqBand>,
    /// Preamp in `dB`.
    pub preamp: f64,
    /// Origin of the profile, e.g. `preset`, `custom` or `unknown`.
    pub source: String,
    /// Measurement rig of imported profiles, `unknown` by default.
    pub rig: String,
    /// Creation timestamp in epoch milliseconds, 0 by default.
    pub added_timestamp: i64,
    /// Output gain in `dB`, `None` when unset.
    pub output_gain_db: Option<f64>,
}

impl EqualizerProfile {
    /// Creates a profile with the Kotlin constructor defaults: preamp 0.0,
    /// source and rig `unknown`, timestamp 0 and no output gain.
    pub fn new(id: &str, name: &str, bands: Vec<ParametricEqBand>) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            bands,
            preamp: 0.0,
            source: "unknown".to_string(),
            rig: "unknown".to_string(),
            added_timestamp: 0,
            output_gain_db: None,
        }
    }

    /// Bands paired with their storage index, sorted stably by frequency,
    /// mirroring `bandsByFrequency`.
    pub fn bands_by_frequency(&self) -> Vec<(usize, ParametricEqBand)> {
        let mut indexed: Vec<(usize, ParametricEqBand)> =
            self.bands.iter().copied().enumerate().collect();
        indexed.sort_by(|a, b| a.1.frequency.total_cmp(&b.1.frequency));
        indexed
    }

    /// Returns a copy with the band at `index` adjusted, mirroring
    /// `withAdjustedBand`. The gain is rounded like
    /// [`ParametricEqBand::with_adjusted_gain`]; the frequency is clamped
    /// between the neighbouring bands (one Hz gap, without moving closely
    /// spaced imported filters) and inside
    /// `MIN_EQUALIZER_FREQUENCY..=max_frequency`.
    ///
    /// Returns the profile unchanged when the band is disabled, its frequency
    /// is outside `MIN_EQUALIZER_FREQUENCY..=max_frequency`, the new frequency
    /// is NaN or nothing would change. Returns [`EqualizerError`] when
    /// `max_frequency` is outside
    /// `MIN_EQUALIZER_FREQUENCY..=MAX_EQUALIZER_FREQUENCY` (Kotlin `require`)
    /// or `index` is out of bounds (Kotlin index exception).
    pub fn with_adjusted_band(
        &self,
        index: usize,
        gain: f64,
        frequency: f64,
        max_frequency: f64,
    ) -> Result<Self, EqualizerError> {
        if !(MIN_EQUALIZER_FREQUENCY..=MAX_EQUALIZER_FREQUENCY).contains(&max_frequency) {
            return Err(EqualizerError::InvalidArgument(
                "maxFrequency must be within MIN_EQUALIZER_FREQUENCY..=MAX_EQUALIZER_FREQUENCY",
            ));
        }
        let Some(&old) = self.bands.get(index) else {
            return Err(EqualizerError::InvalidArgument("band index out of bounds"));
        };
        if !old.enabled
            || !(MIN_EQUALIZER_FREQUENCY..=max_frequency).contains(&old.frequency)
            || frequency.is_nan()
        {
            return Ok(self.clone());
        }
        let ordered = self.bands_by_frequency();
        let Some(position) = ordered
            .iter()
            .position(|(band_index, _)| *band_index == index)
        else {
            return Ok(self.clone());
        };
        let previous = position.checked_sub(1).and_then(|i| ordered.get(i));
        let next = ordered.get(position + 1);
        // Leave one Hz between neighbours, without moving closely spaced
        // imported filters.
        let low = previous
            .map_or(MIN_EQUALIZER_FREQUENCY, |(_, band)| {
                old.frequency.min(band.frequency + 1.0)
            })
            .max(MIN_EQUALIZER_FREQUENCY);
        let high = next
            .map_or(max_frequency, |(_, band)| {
                old.frequency.max(band.frequency - 1.0)
            })
            .min(max_frequency);
        let updated = ParametricEqBand {
            frequency: coerce_in(frequency, low, high),
            ..old.with_adjusted_gain(gain)
        };
        if old == updated {
            return Ok(self.clone());
        }
        let mut bands = self.bands.clone();
        bands[index] = updated;
        Ok(Self {
            bands,
            ..self.clone()
        })
    }
}

/// Kotlin `coerceIn` for computed bounds: clamps `value` into `low..=high`
/// without panicking on inverted or NaN bounds (Kotlin throws for
/// `low > high`; the callers in this module guarantee `low <= high`).
fn coerce_in(value: f64, low: f64, high: f64) -> f64 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

/// Logarithmic band factory, mirroring `createEqualizerBands`: `count` bands
/// between `min_frequency` and `max_frequency` with geometrically rising
/// centre frequencies and a shared Q derived from the frequency ratio.
///
/// The Kotlin defaults are `count = 10`, `min_frequency = 20.0` and
/// `max_frequency = 20000.0`; pass them explicitly. Returns
/// [`EqualizerError`] where Kotlin `require` throws.
pub fn create_equalizer_bands(
    count: usize,
    min_frequency: f64,
    max_frequency: f64,
) -> Result<Vec<ParametricEqBand>, EqualizerError> {
    if count == 0 || count > MAX_EQUALIZER_BANDS {
        return Err(EqualizerError::InvalidArgument(
            "count must be within 1..=MAX_EQUALIZER_BANDS",
        ));
    }
    if !min_frequency.is_finite()
        || !max_frequency.is_finite()
        || min_frequency <= 0.0
        || max_frequency <= min_frequency
    {
        return Err(EqualizerError::InvalidArgument(
            "frequencies must be finite with 0 < minFrequency < maxFrequency",
        ));
    }
    Ok(equalizer_bands(count, min_frequency, max_frequency))
}

/// Infallible core of [`create_equalizer_bands`] for callers that already
/// validated the arguments (the preset factory uses the constant defaults).
fn equalizer_bands(count: usize, min_frequency: f64, max_frequency: f64) -> Vec<ParametricEqBand> {
    let ratio = (max_frequency / min_frequency).powf(1.0 / count as f64);
    let q = ratio.sqrt() / (ratio - 1.0);
    (0..count)
        .map(|index| ParametricEqBand {
            frequency: min_frequency * ratio.powf(index as f64 + 0.5),
            gain: 0.0,
            q,
            filter_type: FilterType::Pk,
            enabled: true,
        })
        .collect()
}

/// Active equalizer configuration, mirroring the Kotlin
/// `EqualizerConfiguration` data class. How the configuration is selected and
/// persisted (the Kotlin `EqualizerProfiles` object) is not ported.
#[derive(Debug, Clone, PartialEq)]
pub struct EqualizerConfiguration {
    /// The active profile, `None` when the equalizer works without one.
    pub profile: Option<EqualizerProfile>,
    /// Output gain (preamp) in `dB`.
    pub preamp_db: f64,
}

impl EqualizerConfiguration {
    /// Whether the configuration leaves the signal unchanged, mirroring
    /// `isIdentity`.
    pub fn is_identity(&self) -> bool {
        self.preamp_db == 0.0
            && match &self.profile {
                None => true,
                Some(profile) => {
                    profile.preamp == 0.0 && profile.bands.iter().all(|band| band.is_identity())
                }
            }
    }
}

/// The 11 factory presets, mirroring the Kotlin `EqualizerPreset` enum with
/// its exact gain tables (10 bands each).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EqualizerPreset {
    /// `FLAT` in Kotlin.
    Flat,
    /// `COMMUTE` in Kotlin.
    Commute,
    /// `BASS` in Kotlin.
    Bass,
    /// `TREBLE` in Kotlin.
    Treble,
    /// `VOCAL` in Kotlin.
    Vocal,
    /// `POP` in Kotlin.
    Pop,
    /// `ROCK` in Kotlin.
    Rock,
    /// `ELECTRONIC` in Kotlin.
    Electronic,
    /// `ACOUSTIC` in Kotlin.
    Acoustic,
    /// `LOUDNESS` in Kotlin.
    Loudness,
    /// `V_SHAPE` in Kotlin.
    VShape,
}

impl EqualizerPreset {
    /// All presets in declaration order, like Kotlin
    /// `EqualizerPreset.entries`.
    pub const ALL: [Self; 11] = [
        Self::Flat,
        Self::Commute,
        Self::Bass,
        Self::Treble,
        Self::Vocal,
        Self::Pop,
        Self::Rock,
        Self::Electronic,
        Self::Acoustic,
        Self::Loudness,
        Self::VShape,
    ];

    /// The exact gain table of the preset, mirroring `EqualizerPreset.gains`.
    pub fn gains(&self) -> &'static [f64; 10] {
        match self {
            Self::Flat => &[0.0; 10],
            Self::Commute => &[-2.0, 0.0, 2.0, 1.5, 3.0, 4.0, 3.5, 2.5, 2.0, 1.5],
            Self::Bass => &[6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            Self::Treble => &[0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0],
            Self::Vocal => &[-3.0, -2.0, -1.0, 0.0, 2.0, 3.0, 3.0, 1.0, 0.0, -1.0],
            Self::Pop => &[1.5, 3.0, 3.5, 2.0, 0.0, -0.5, 1.0, 2.5, 3.5, 2.5],
            Self::Rock => &[4.0, 3.0, 1.0, -1.0, -2.0, -1.0, 1.0, 2.0, 3.0, 4.0],
            Self::Electronic => &[5.0, 4.5, 2.5, 0.0, -1.0, 1.0, 1.5, 3.0, 4.5, 4.0],
            Self::Acoustic => &[2.0, 2.5, 1.5, 0.0, 1.0, 2.0, 2.5, 2.5, 2.0, 1.5],
            Self::Loudness => &[4.5, 3.5, 1.5, 0.0, -0.5, 0.0, 1.0, 2.0, 3.5, 4.5],
            Self::VShape => &[5.0, 4.0, 2.0, 0.0, -2.0, -2.0, 0.0, 2.0, 4.0, 5.0],
        }
    }

    /// The Kotlin enum constant name (e.g. `V_SHAPE`), used for profile ids.
    pub fn kotlin_name(&self) -> &'static str {
        match self {
            Self::Flat => "FLAT",
            Self::Commute => "COMMUTE",
            Self::Bass => "BASS",
            Self::Treble => "TREBLE",
            Self::Vocal => "VOCAL",
            Self::Pop => "POP",
            Self::Rock => "ROCK",
            Self::Electronic => "ELECTRONIC",
            Self::Acoustic => "ACOUSTIC",
            Self::Loudness => "LOUDNESS",
            Self::VShape => "V_SHAPE",
        }
    }

    /// Profile id of the preset, mirroring `profileId`
    /// (`preset_<lowercased enum name>`).
    pub fn profile_id(&self) -> String {
        format!("preset_{}", self.kotlin_name().to_ascii_lowercase())
    }

    /// Builds the preset profile, mirroring the private Kotlin
    /// `presetProfile`: 10 logarithmic bands between 20 Hz and 20 kHz with
    /// the preset gains, source `preset` and output gain 0.0 `dB`. This was
    /// private in Kotlin because only the settings-backed `EqualizerProfiles`
    /// object used it; it is public here so presets stay usable without that
    /// object.
    pub fn profile(&self, name: &str) -> EqualizerProfile {
        let gains = self.gains();
        let bands = equalizer_bands(
            gains.len(),
            MIN_EQUALIZER_FREQUENCY,
            MAX_EQUALIZER_FREQUENCY,
        )
        .into_iter()
        .zip(gains.iter())
        .map(|(band, &gain)| ParametricEqBand { gain, ..band })
        .collect();
        EqualizerProfile {
            id: self.profile_id(),
            name: name.to_string(),
            bands,
            preamp: 0.0,
            source: "preset".to_string(),
            rig: "unknown".to_string(),
            added_timestamp: 0,
            output_gain_db: Some(0.0),
        }
    }
}

/// Maps a filter-type token of an AutoEq/Equalizer APO line to its type,
/// mirroring the Kotlin `filterTypes` map (keys compared upper-cased).
fn filter_type_for_token(token: &str) -> Option<FilterType> {
    match token.to_ascii_uppercase().as_str() {
        "PK" | "PEQ" => Some(FilterType::Pk),
        "LS" | "LSC" => Some(FilterType::Lsc),
        "HS" | "HSC" => Some(FilterType::Hsc),
        "LP" | "LPQ" => Some(FilterType::Lpq),
        "HP" | "HPQ" => Some(FilterType::Hpq),
        _ => None,
    }
}

/// Value of the token following the first token equal to `key`
/// (case-insensitive), mirroring the local `after` function of
/// `parseParametricEq`.
fn token_value_after(tokens: &[&str], key: &str) -> Option<f64> {
    tokens
        .iter()
        .position(|token| token.eq_ignore_ascii_case(key))
        .and_then(|index| tokens.get(index + 1))
        .and_then(|token| token.parse::<f64>().ok())
}

/// Parses AutoEq/Equalizer APO text, mirroring `parseParametricEq`. Returns
/// the preamp and the bands, or `None` for unusable or out-of-range profiles
/// (Kotlin returns null). Lines are split on `\n` and `\r`; a `\r\n` pair
/// yields an extra empty line that is ignored. See the module documentation
/// for the small parsing deviations (whitespace, case folding, float syntax).
pub fn parse_parametric_eq(content: &str) -> Option<(f64, Vec<ParametricEqBand>)> {
    let mut preamp = 0.0;
    let mut bands: Vec<ParametricEqBand> = Vec::new();
    let content = content.strip_prefix('\u{FEFF}').unwrap_or(content);
    for line in content.split(['\n', '\r']) {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some(&first) = tokens.first() else {
            continue;
        };
        if first.eq_ignore_ascii_case("Preamp:") {
            let value = tokens.get(1).and_then(|token| token.parse::<f64>().ok())?;
            preamp = value;
        } else if first
            .get(..6)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("Filter"))
        {
            if !tokens.iter().any(|token| token.eq_ignore_ascii_case("ON")) {
                continue;
            }
            let Some(filter_type) = tokens.iter().find_map(|token| filter_type_for_token(token))
            else {
                continue;
            };
            let Some(frequency) = token_value_after(&tokens, "Fc") else {
                continue;
            };
            // Pass filters carry no gain; shelves without Q use the
            // cookbook's S=1 slope (Q 0.707).
            let gain = match token_value_after(&tokens, "Gain") {
                Some(gain) => gain,
                None if matches!(filter_type, FilterType::Lpq | FilterType::Hpq) => 0.0,
                None => continue,
            };
            let q = token_value_after(&tokens, "Q").unwrap_or(0.707);
            bands.push(ParametricEqBand {
                frequency,
                gain,
                q,
                filter_type,
                enabled: true,
            });
        }
    }
    let valid = !bands.is_empty()
        && bands.len() <= MAX_EQUALIZER_BANDS
        && (-50.0..=50.0).contains(&preamp)
        && bands.iter().all(|band| {
            (1.0..=100_000.0).contains(&band.frequency)
                && (MIN_EQUALIZER_BAND_GAIN_DB..=MAX_EQUALIZER_BAND_GAIN_DB).contains(&band.gain)
                && band.q > 0.0
                && band.q <= 20.0
        });
    if valid {
        Some((preamp, bands))
    } else {
        None
    }
}

/// RBJ biquad chain with preamp and limiter, mirroring the Kotlin
/// `ParametricEqualizer`. Use one instance per audio pipeline because the
/// filter state is not thread-safe (same as Kotlin).
///
/// The Kotlin constructor `require`s a positive sample rate and channel
/// count; the fallible constructors return [`EqualizerError`] instead.
#[derive(Debug)]
pub struct ParametricEqualizer {
    sample_rate: f64,
    channel_count: usize,
    profile: Option<EqualizerProfile>,
    /// Per filter: b0, b1, b2, a1, a2 (normalized by a0).
    coefficients: Vec<[f64; 5]>,
    applied_bands: Vec<ParametricEqBand>,
    active_filters: Vec<usize>,
    /// Per filter: x1, x2, y1, y2 for each channel.
    state: Vec<Vec<f64>>,
    preamp_gain: f64,
    peak_envelope: f64,
    peak_hold_frames: u32,
    sustained_overload_ratio: f64,
    peak_hold_duration: u32,
    sustained_overload_alpha: f64,
    release_decay: f64,
    gain_reduction_db: f64,
    processing_buffer: Vec<f64>,
}

impl ParametricEqualizer {
    /// Creates an equalizer with the Kotlin default buffer size
    /// (`sample_rate / 10` frames).
    pub fn new(sample_rate: u32, channel_count: usize) -> Result<Self, EqualizerError> {
        Self::with_buffer_frames(sample_rate, channel_count, (sample_rate / 10) as usize)
    }

    /// Creates an equalizer with an explicit initial buffer size in frames,
    /// mirroring the Kotlin `initialBufferFrames` constructor parameter.
    pub fn with_buffer_frames(
        sample_rate: u32,
        channel_count: usize,
        initial_buffer_frames: usize,
    ) -> Result<Self, EqualizerError> {
        if sample_rate == 0 || channel_count == 0 {
            return Err(EqualizerError::InvalidArgument(
                "sampleRate > 0 && channelCount > 0 required",
            ));
        }
        let sample_rate = f64::from(sample_rate);
        let sustained_overload_duration = ((sample_rate * SUSTAIN_DETECTION_SECONDS) as u32).max(1);
        Ok(Self {
            sample_rate,
            channel_count,
            profile: None,
            coefficients: Vec::new(),
            applied_bands: Vec::new(),
            active_filters: Vec::new(),
            state: Vec::new(),
            preamp_gain: 1.0,
            peak_envelope: 0.0,
            peak_hold_frames: 0,
            sustained_overload_ratio: 0.0,
            peak_hold_duration: (sample_rate * PEAK_HOLD_SECONDS) as u32,
            sustained_overload_alpha: 1.0 / f64::from(sustained_overload_duration),
            release_decay: (-1.0 / (sample_rate * LIMITER_RELEASE_SECONDS)).exp(),
            gain_reduction_db: 0.0,
            processing_buffer: vec![0.0; (initial_buffer_frames * channel_count).max(1)],
        })
    }

    /// Applies a profile, mirroring `update`. Returns whether the passed
    /// profile is set (Kotlin returns `profile != null`).
    ///
    /// Bands that are disabled, outside `0..sample_rate/2`, or have a
    /// non-finite gain or a non-positive/non-finite Q are skipped. Identity
    /// bands keep their coefficients but are excluded from processing.
    /// Unlike Kotlin (which compares profile references with `!==`), the port
    /// compares profile values; see the module documentation.
    pub fn update(&mut self, profile: Option<&EqualizerProfile>) -> bool {
        let changed = match (profile, &self.profile) {
            (None, None) => false,
            (Some(new), Some(current)) => new != current,
            _ => true,
        };
        if !changed {
            return profile.is_some();
        }
        self.profile = profile.cloned();
        let sample_rate = self.sample_rate;
        let bands: Vec<ParametricEqBand> = profile
            .map(|p| p.bands.as_slice())
            .unwrap_or(&[])
            .iter()
            .copied()
            .filter(|band| {
                band.enabled
                    && band.frequency > 0.0
                    && band.frequency < sample_rate / 2.0
                    && band.gain.is_finite()
                    && band.q.is_finite()
                    && band.q > 0.0
            })
            .collect();
        let same_topology = bands.len() == self.applied_bands.len()
            && bands
                .iter()
                .zip(self.applied_bands.iter())
                .all(|(after, before)| before.filter_type == after.filter_type);
        let active: Vec<usize> = bands
            .iter()
            .enumerate()
            .filter(|(_, band)| !band.is_identity())
            .map(|(index, _)| index)
            .collect();
        if !same_topology {
            self.state = vec![vec![0.0; self.channel_count * 4]; bands.len()];
        } else {
            // A skipped band's state stopped advancing; restart it rather than
            // replaying stale history.
            for &index in &active {
                if !self.active_filters.contains(&index) {
                    self.state[index].fill(0.0);
                }
            }
        }
        self.active_filters = active;
        let previous_bands = std::mem::take(&mut self.applied_bands);
        let previous_coefficients = std::mem::take(&mut self.coefficients);
        self.coefficients = bands
            .iter()
            .enumerate()
            .map(|(index, band)| {
                match (previous_bands.get(index), previous_coefficients.get(index)) {
                    (Some(previous_band), Some(previous)) if previous_band == band => *previous,
                    _ => Self::coefficients_for(band, sample_rate),
                }
            })
            .collect();
        self.applied_bands = bands;
        self.preamp_gain = 10.0f64.powf(profile.map(|p| p.preamp).unwrap_or(0.0) / 20.0);
        self.sustained_overload_ratio = 0.0;
        profile.is_some()
    }

    /// Filters one sample of one channel, mirroring `process`, and applies
    /// the preamp at the end. Samples for a channel outside
    /// `0..channel_count` return the preamp-scaled input unchanged (Kotlin
    /// throws an index exception; see the module documentation).
    pub fn process(&mut self, sample: f64, channel: usize) -> f64 {
        if channel >= self.channel_count {
            return sample * self.preamp_gain;
        }
        let mut x = sample;
        for &index in &self.active_filters {
            let c = &self.coefficients[index];
            let s = &mut self.state[index];
            let o = channel * 4;
            let y = c[0] * x + c[1] * s[o] + c[2] * s[o + 1] - c[3] * s[o + 2] - c[4] * s[o + 3];
            s[o + 1] = s[o];
            s[o] = x;
            s[o + 3] = s[o + 2];
            s[o + 2] = y;
            x = y;
        }
        x * self.preamp_gain
    }

    /// Magnitude response at `frequency` in `dB`, mirroring `responseDb`
    /// (includes the preamp and all applied bands; identity bands contribute
    /// 0 `dB`). Returns [`EqualizerError`] when `frequency` is outside
    /// `0.0..=sample_rate/2` (Kotlin `require`). Like the Kotlin original,
    /// the result can be infinite at exactly 0 Hz or Nyquist when a filter
    /// has a zero there.
    pub fn response_db(&self, frequency: f64) -> Result<f64, EqualizerError> {
        if !(0.0..=self.sample_rate / 2.0).contains(&frequency) {
            return Err(EqualizerError::InvalidArgument(
                "frequency must be within 0.0..=sampleRate/2",
            ));
        }
        let w = 2.0 * PI * frequency / self.sample_rate;
        let cos_w = w.cos();
        let sin_w = w.sin();
        let cos_2w = (2.0 * w).cos();
        let sin_2w = (2.0 * w).sin();
        let mut db = 20.0 * self.preamp_gain.log10();
        for c in &self.coefficients {
            let real_numerator = c[0] + c[1] * cos_w + c[2] * cos_2w;
            let imaginary_numerator = c[1] * sin_w + c[2] * sin_2w;
            let real_denominator = 1.0 + c[3] * cos_w + c[4] * cos_2w;
            let imaginary_denominator = c[3] * sin_w + c[4] * sin_2w;
            db += 10.0
                * ((real_numerator * real_numerator + imaginary_numerator * imaginary_numerator)
                    / (real_denominator * real_denominator
                        + imaginary_denominator * imaginary_denominator))
                    .log10();
        }
        Ok(db)
    }

    /// Whether PCM16 output can bypass the DSP, mirroring `canBypassPcm16`:
    /// no active filters, unity preamp, zero output gain and an idle limiter.
    /// PCM16 cannot overshoot full scale, but an existing limiter hold or
    /// release must finish.
    pub fn can_bypass_pcm16(&self, output_gain_db: f64) -> bool {
        self.active_filters.is_empty()
            && self.preamp_gain == 1.0
            && output_gain_db == 0.0
            && self.peak_envelope <= LIMITER_CEILING
            && self.sustained_overload_ratio == 0.0
    }

    /// Whether unity float PCM can bypass the DSP, mirroring
    /// `canBypassUnityFloat`: additionally no limiter peak hold may be
    /// active.
    pub fn can_bypass_unity_float(&self, output_gain_db: f64) -> bool {
        self.can_bypass_pcm16(output_gain_db) && self.peak_hold_frames == 0
    }

    /// Filters interleaved PCM16 samples in place, mirroring `processPcm16`.
    /// `count` is clamped to the slice length (Kotlin throws for
    /// `count > samples.size`); pass `samples.len()` for the Kotlin default.
    /// `output_gain_db` is clamped to +/-12 `dB` like in Kotlin; pass 0.0 for
    /// its default.
    pub fn process_pcm16(&mut self, samples: &mut [i16], count: usize, output_gain_db: f64) {
        let count = count.min(samples.len());
        if self.can_bypass_pcm16(output_gain_db) {
            return;
        }
        let output_gain =
            10.0f64.powf(output_gain_db.clamp(MIN_AUDIO_PREAMP_DB, MAX_AUDIO_BOOST_DB) / 20.0);
        let identity_config =
            self.active_filters.is_empty() && self.preamp_gain == 1.0 && output_gain == 1.0;
        if self.processing_buffer.len() < count {
            self.processing_buffer = vec![0.0; count];
        }
        for (buffer_sample, sample) in self
            .processing_buffer
            .iter_mut()
            .zip(samples.iter())
            .take(count)
        {
            *buffer_sample = f64::from(*sample) / 32768.0;
        }
        self.filter_buffer(count);
        self.limit_frames(count, output_gain, identity_config);
        for (buffer_sample, sample) in self
            .processing_buffer
            .iter()
            .zip(samples.iter_mut())
            .take(count)
        {
            let y = *buffer_sample * 32768.0;
            *sample = round_to_int(y.clamp(-32768.0, 32767.0)) as i16;
        }
    }

    /// Filters interleaved float PCM samples in place, mirroring
    /// `processPcmFloat`. When the DSP can be bypassed and every sample is
    /// within full scale, the buffer is left untouched and the gain reduction
    /// is reset. `count` and `output_gain_db` behave like in
    /// [`ParametricEqualizer::process_pcm16`].
    pub fn process_pcm_float(&mut self, samples: &mut [f32], count: usize, output_gain_db: f64) {
        let count = count.min(samples.len());
        if self.can_bypass_unity_float(output_gain_db)
            && (0..count).all(|i| (-1.0f32..=1.0f32).contains(&samples[i]))
        {
            self.gain_reduction_db = 0.0;
            return;
        }
        let output_gain =
            10.0f64.powf(output_gain_db.clamp(MIN_AUDIO_PREAMP_DB, MAX_AUDIO_BOOST_DB) / 20.0);
        let identity_config =
            self.active_filters.is_empty() && self.preamp_gain == 1.0 && output_gain == 1.0;
        if self.processing_buffer.len() < count {
            self.processing_buffer = vec![0.0; count];
        }
        for (buffer_sample, sample) in self
            .processing_buffer
            .iter_mut()
            .zip(samples.iter())
            .take(count)
        {
            *buffer_sample = f64::from(*sample);
        }
        self.filter_buffer(count);
        self.limit_frames(count, output_gain, identity_config);
        for (buffer_sample, sample) in self
            .processing_buffer
            .iter()
            .zip(samples.iter_mut())
            .take(count)
        {
            *sample = (*buffer_sample).clamp(-1.0, 1.0) as f32;
        }
    }

    /// Current limiter gain reduction in `dB`, mirroring `gainReductionDb`.
    pub fn gain_reduction_db(&self) -> f64 {
        self.gain_reduction_db
    }

    /// Clears the filter state and the limiter state, mirroring `reset`. The
    /// applied profile is kept.
    pub fn reset(&mut self) {
        for channel_state in &mut self.state {
            channel_state.fill(0.0);
        }
        self.peak_envelope = 0.0;
        self.peak_hold_frames = 0;
        self.sustained_overload_ratio = 0.0;
        self.gain_reduction_db = 0.0;
    }

    /// RBJ cookbook coefficients for one band, normalized by a0, mirroring
    /// `coefficientsFor`. Returns `[b0, b1, b2, a1, a2]`.
    fn coefficients_for(band: &ParametricEqBand, sample_rate: f64) -> [f64; 5] {
        let a = 10.0f64.powf(band.gain / 40.0);
        let w = 2.0 * PI * band.frequency / sample_rate;
        let cos_w = w.cos();
        let alpha = w.sin() / (2.0 * band.q);
        let shelf = 2.0 * a.sqrt() * alpha;
        let (b, a_coeffs): ([f64; 3], [f64; 3]) = match band.filter_type {
            FilterType::Pk => (
                [1.0 + alpha * a, -2.0 * cos_w, 1.0 - alpha * a],
                [1.0 + alpha / a, -2.0 * cos_w, 1.0 - alpha / a],
            ),
            FilterType::Lsc => (
                [
                    a * ((a + 1.0) - (a - 1.0) * cos_w + shelf),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w),
                    a * ((a + 1.0) - (a - 1.0) * cos_w - shelf),
                ],
                [
                    (a + 1.0) + (a - 1.0) * cos_w + shelf,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cos_w),
                    (a + 1.0) + (a - 1.0) * cos_w - shelf,
                ],
            ),
            FilterType::Hsc => (
                [
                    a * ((a + 1.0) + (a - 1.0) * cos_w + shelf),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w),
                    a * ((a + 1.0) + (a - 1.0) * cos_w - shelf),
                ],
                [
                    (a + 1.0) - (a - 1.0) * cos_w + shelf,
                    2.0 * ((a - 1.0) - (a + 1.0) * cos_w),
                    (a + 1.0) - (a - 1.0) * cos_w - shelf,
                ],
            ),
            FilterType::Lpq => (
                [(1.0 - cos_w) / 2.0, 1.0 - cos_w, (1.0 - cos_w) / 2.0],
                [1.0 + alpha, -2.0 * cos_w, 1.0 - alpha],
            ),
            FilterType::Hpq => (
                [(1.0 + cos_w) / 2.0, -(1.0 + cos_w), (1.0 + cos_w) / 2.0],
                [1.0 + alpha, -2.0 * cos_w, 1.0 - alpha],
            ),
        };
        let a0 = a_coeffs[0];
        [
            b[0] / a0,
            b[1] / a0,
            b[2] / a0,
            a_coeffs[1] / a0,
            a_coeffs[2] / a0,
        ]
    }

    /// Filters the processing buffer in place (interleaved channels) and then
    /// applies the preamp, mirroring `filterBuffer`.
    fn filter_buffer(&mut self, count: usize) {
        let channel_count = self.channel_count;
        let preamp_gain = self.preamp_gain;
        for &index in &self.active_filters {
            let c = &self.coefficients[index];
            let (b0, b1, b2, a1, a2) = (c[0], c[1], c[2], c[3], c[4]);
            let s = &mut self.state[index];
            for channel in 0..channel_count {
                let o = channel * 4;
                let (mut x1, mut x2, mut y1, mut y2) = (s[o], s[o + 1], s[o + 2], s[o + 3]);
                let mut i = channel;
                while i < count {
                    let x = self.processing_buffer[i];
                    let y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
                    x2 = x1;
                    x1 = x;
                    y2 = y1;
                    y1 = y;
                    self.processing_buffer[i] = y;
                    i += channel_count;
                }
                s[o] = x1;
                s[o + 1] = x2;
                s[o + 2] = y1;
                s[o + 3] = y2;
            }
        }
        if preamp_gain != 1.0 {
            for sample in self.processing_buffer.iter_mut().take(count) {
                *sample *= preamp_gain;
            }
        }
    }

    /// Applies the output gain and the limiter to the processing buffer,
    /// mirroring `limitFrames` (peak hold, sustained-overload detection,
    /// release, soft clip / overshoot saturation).
    fn limit_frames(&mut self, count: usize, output_gain: f64, identity_config: bool) {
        let channel_count = self.channel_count;
        let peak_hold_duration = self.peak_hold_duration;
        let sustained_overload_alpha = self.sustained_overload_alpha;
        let release_decay = self.release_decay;
        let mut peak_envelope = self.peak_envelope;
        let mut peak_hold_frames = self.peak_hold_frames;
        let mut sustained_overload_ratio = self.sustained_overload_ratio;
        let mut frame_start = 0;
        let mut last_gain = 1.0;
        while frame_start < count {
            let frame_end = (frame_start + channel_count).min(count);
            let mut raw_peak = 0.0f64;
            let mut saturated_peak = 0.0f64;
            for sample in self
                .processing_buffer
                .iter_mut()
                .take(frame_end)
                .skip(frame_start)
            {
                let x = *sample * output_gain;
                *sample = x;
                raw_peak = raw_peak.max(x.abs());
                let saturated = if identity_config {
                    saturate_overshoot(x)
                } else {
                    soft_clip(x)
                };
                saturated_peak = saturated_peak.max(saturated.abs());
            }
            // A rolling overload fraction spans waveform cycles, so periodic
            // peaks drive limiting without counting isolated transients.
            let overload_target =
                if raw_peak > 1.0 || (!identity_config && raw_peak > LIMITER_CEILING) {
                    1.0
                } else {
                    0.0
                };
            sustained_overload_ratio +=
                (overload_target - sustained_overload_ratio) * sustained_overload_alpha;
            if overload_target == 0.0 && sustained_overload_ratio < LIMITER_STATE_EPSILON {
                sustained_overload_ratio = 0.0;
            }
            let sustained = sustained_overload_ratio >= SUSTAINED_OVERLOAD_RATIO;
            let peak = if sustained { raw_peak } else { saturated_peak };
            // Unity EQ absorbs isolated overshoot continuously. Only sustained
            // overload or a release already in progress changes the gain
            // applied to valid PCM.
            let gain = if identity_config && !sustained {
                limiter_gain(
                    &mut peak_envelope,
                    &mut peak_hold_frames,
                    peak_hold_duration,
                    release_decay,
                    LIMITER_CEILING,
                    false,
                )
            } else {
                limiter_gain(
                    &mut peak_envelope,
                    &mut peak_hold_frames,
                    peak_hold_duration,
                    release_decay,
                    peak,
                    true,
                )
            };
            last_gain = gain;
            for sample in self
                .processing_buffer
                .iter_mut()
                .take(frame_end)
                .skip(frame_start)
            {
                let x = *sample * gain;
                *sample = if identity_config {
                    saturate_overshoot(x)
                } else {
                    soft_clip(x)
                };
            }
            frame_start = frame_end;
        }
        self.peak_envelope = peak_envelope;
        self.peak_hold_frames = peak_hold_frames;
        self.sustained_overload_ratio = sustained_overload_ratio;
        self.gain_reduction_db = -20.0 * last_gain.log10();
    }
}

/// Soft clipper above 0.88, mirroring `softClip`.
fn soft_clip(sample: f64) -> f64 {
    let magnitude = sample.abs();
    if magnitude <= SOFT_CLIP_THRESHOLD {
        return sample;
    }
    let diff = magnitude - SOFT_CLIP_THRESHOLD;
    let range = 1.0 - SOFT_CLIP_THRESHOLD;
    let compressed = SOFT_CLIP_THRESHOLD + range * (diff / range).tanh();
    if sample < 0.0 {
        -compressed
    } else {
        compressed
    }
}

/// Continuous and monotonic at full scale: valid PCM is unchanged and
/// overshoot saturates upward, mirroring `saturateOvershoot`.
fn saturate_overshoot(sample: f64) -> f64 {
    let magnitude = sample.abs();
    if magnitude <= 1.0 {
        return sample;
    }
    let headroom = 1.0 - LIMITER_CEILING;
    let compressed = 1.0 + headroom * (1.0 - (-(magnitude - 1.0) / headroom).exp());
    if sample < 0.0 {
        -compressed
    } else {
        compressed
    }
}

/// Limiter gain for one frame, mirroring `limiterGain`: attack with peak
/// hold, then an asymptotic release that ends below PCM16 precision.
fn limiter_gain(
    peak_envelope: &mut f64,
    peak_hold_frames: &mut u32,
    peak_hold_duration: u32,
    release_decay: f64,
    peak: f64,
    allow_attack: bool,
) -> f64 {
    if allow_attack && peak >= *peak_envelope {
        *peak_envelope = peak;
        *peak_hold_frames = peak_hold_duration;
    } else if *peak_hold_frames > 0 {
        *peak_hold_frames -= 1;
    } else {
        *peak_envelope = peak + (*peak_envelope - peak) * release_decay;
        // End the asymptotic release below PCM16 precision so unity
        // processing can sleep.
        if (*peak_envelope - peak).abs() < LIMITER_STATE_EPSILON {
            *peak_envelope = peak;
        }
    }
    // Hold the detected peak across waveform cycles instead of reshaping
    // each sample.
    if *peak_envelope > LIMITER_CEILING {
        LIMITER_CEILING / *peak_envelope
    } else {
        1.0
    }
}

/// Kotlin `roundToInt` (ties towards positive infinity), which differs from
/// `f64::round` (ties away from zero).
fn round_to_int(value: f64) -> i32 {
    (value + 0.5).floor() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 48000;

    /// Builds a band with the given parameters, enabled.
    fn band(filter_type: FilterType, frequency: f64, gain: f64, q: f64) -> ParametricEqBand {
        ParametricEqBand {
            frequency,
            gain,
            q,
            filter_type,
            enabled: true,
        }
    }

    /// Builds a mono test profile with the given bands and preamp.
    fn profile_with(bands: Vec<ParametricEqBand>, preamp: f64) -> EqualizerProfile {
        EqualizerProfile {
            preamp,
            ..EqualizerProfile::new("test", "Test", bands)
        }
    }

    /// Builds a mono equalizer at 48 kHz with the given profile applied.
    fn eq_with(profile: &EqualizerProfile) -> ParametricEqualizer {
        let mut eq = ParametricEqualizer::new(SR, 1).unwrap();
        assert!(eq.update(Some(profile)));
        eq
    }

    /// Asserts `actual` is within `relative_tolerance` of `expected`, scaled
    /// by the magnitude of `expected` (at least 1).
    fn assert_relative_close(actual: f64, expected: f64, relative_tolerance: f64) {
        let scale = expected.abs().max(1.0);
        assert!(
            (actual - expected).abs() <= relative_tolerance * scale,
            "expected {expected}, got {actual}"
        );
    }

    /// Reference coefficients computed independently from the RBJ audio EQ
    /// cookbook at 48 kHz (not from the implementation under test).
    const PK_REFERENCE: [f64; 5] = [
        1.0315779106167673,
        -1.9199761435975966,
        0.9049656314387664,
        -1.9199761435975966,
        0.9365435420555338,
    ];

    #[test]
    fn coefficients_match_rbj_reference() {
        let cases: [(FilterType, f64, f64, f64, [f64; 5]); 5] = [
            (FilterType::Pk, 1000.0, 6.0, 1.41, PK_REFERENCE),
            (
                FilterType::Lsc,
                200.0,
                -4.5,
                0.707,
                [
                    0.9952026114207762,
                    -1.958032672863993,
                    0.9633480667959916,
                    -1.9578568608065567,
                    0.9587264902742043,
                ],
            ),
            (
                FilterType::Hsc,
                5000.0,
                3.5,
                0.707,
                [
                    1.3676879574685195,
                    -1.6211848267810847,
                    0.5907018197756186,
                    -1.027590981810143,
                    0.36479593227319657,
                ],
            ),
            (
                FilterType::Lpq,
                8000.0,
                0.0,
                0.707,
                [
                    0.15504213216802432,
                    0.31008426433604863,
                    0.15504213216802432,
                    -0.6201685286720976,
                    0.24033705734419478,
                ],
            ),
            (
                FilterType::Hpq,
                40.0,
                0.0,
                0.707,
                [
                    0.996303887904357,
                    -1.992607775808714,
                    0.996303887904357,
                    -1.9925941186279261,
                    0.9926214329895018,
                ],
            ),
        ];
        for (filter_type, frequency, gain, q, expected) in cases {
            let actual = ParametricEqualizer::coefficients_for(
                &band(filter_type, frequency, gain, q),
                f64::from(SR),
            );
            for i in 0..5 {
                assert_relative_close(actual[i], expected[i], 1e-12);
            }
        }
    }

    #[test]
    fn zero_gain_peak_and_shelf_bands_are_identity() {
        for filter_type in [FilterType::Pk, FilterType::Lsc, FilterType::Hsc] {
            let identity_band = band(filter_type, 1000.0, 0.0, 1.41);
            assert!(identity_band.is_identity());
            // Zero-gain peaking/shelf filters have identical numerator and
            // denominator, so the normalized coefficients are [1, x, y, x, y].
            let c = ParametricEqualizer::coefficients_for(&identity_band, f64::from(SR));
            assert_relative_close(c[0], 1.0, 1e-12);
            assert_relative_close(c[1], c[3], 1e-12);
            assert_relative_close(c[2], c[4], 1e-12);
            // A profile of only identity bands bypasses processing entirely.
            let mut eq = eq_with(&profile_with(vec![identity_band], 0.0));
            assert!(eq.can_bypass_pcm16(0.0));
            assert_eq!(eq.process(0.3, 0), 0.3);
            assert_relative_close(eq.response_db(1000.0).unwrap(), 0.0, 1e-9);
        }
        // Pass filters are never identity, even with zero gain.
        assert!(!band(FilterType::Lpq, 1000.0, 0.0, 0.707).is_identity());
        assert!(!band(FilterType::Hpq, 1000.0, 0.0, 0.707).is_identity());
        assert!(!band(FilterType::Pk, 1000.0, 6.0, 1.41).is_identity());
        // Disabled bands are identity regardless of gain and type.
        let mut disabled = band(FilterType::Pk, 1000.0, 6.0, 1.41);
        disabled.enabled = false;
        assert!(disabled.is_identity());
    }

    #[test]
    fn response_db_matches_reference_and_analytic_values() {
        // Peaking: exactly the gain at the centre frequency, near unity far
        // away (reference values from the independent RBJ computation).
        let eq = eq_with(&profile_with(
            vec![band(FilterType::Pk, 1000.0, 6.0, 1.41)],
            0.0,
        ));
        assert_relative_close(eq.response_db(1000.0).unwrap(), 6.0, 1e-9);
        assert_relative_close(eq.response_db(100.0).unwrap(), 0.032993705364150805, 1e-9);
        assert_relative_close(eq.response_db(10000.0).unwrap(), 0.024052706024031808, 1e-9);

        // Low shelf: gain at DC, half gain at the corner, unity at Nyquist.
        let eq = eq_with(&profile_with(
            vec![band(FilterType::Lsc, 200.0, -4.5, 0.707)],
            0.0,
        ));
        assert_relative_close(eq.response_db(0.0).unwrap(), -4.5, 1e-9);
        assert_relative_close(eq.response_db(200.0).unwrap(), -2.25, 1e-9);
        assert_relative_close(eq.response_db(24000.0).unwrap(), 0.0, 1e-9);

        // High shelf: unity at DC, half gain at the corner, gain at Nyquist.
        let eq = eq_with(&profile_with(
            vec![band(FilterType::Hsc, 5000.0, 3.5, 0.707)],
            0.0,
        ));
        assert_relative_close(eq.response_db(0.0).unwrap(), 0.0, 1e-9);
        assert_relative_close(eq.response_db(5000.0).unwrap(), 1.75, 1e-9);
        assert_relative_close(eq.response_db(24000.0).unwrap(), 3.5, 1e-9);

        // Low pass: unity at DC, about -3 dB at the cutoff (Q near 1/sqrt(2)),
        // deep stopband above; the zero at Nyquist gives -infinity.
        let eq = eq_with(&profile_with(
            vec![band(FilterType::Lpq, 8000.0, 0.0, 0.707)],
            0.0,
        ));
        assert_relative_close(eq.response_db(0.0).unwrap(), 0.0, 1e-9);
        assert_relative_close(eq.response_db(8000.0).unwrap(), -3.011611724062011, 1e-9);
        assert_relative_close(eq.response_db(16000.0).unwrap(), -19.138426506726383, 1e-9);
        assert!(eq.response_db(24000.0).unwrap() < -300.0);

        // High pass: deep stopband at DC, about -3 dB at the cutoff, unity at
        // Nyquist.
        let eq = eq_with(&profile_with(
            vec![band(FilterType::Hpq, 40.0, 0.0, 0.707)],
            0.0,
        ));
        assert!(eq.response_db(0.0).unwrap() < -300.0);
        assert_relative_close(eq.response_db(40.0).unwrap(), -3.0116117240767384, 1e-9);
        assert_relative_close(eq.response_db(24000.0).unwrap(), 0.0, 1e-9);

        // The preamp shifts the whole response.
        let eq = eq_with(&profile_with(vec![], -6.0));
        assert_relative_close(eq.response_db(1000.0).unwrap(), -6.0, 1e-9);
    }

    #[test]
    fn gain_adjustment_rounds_to_half_db_with_ties_to_even() {
        let pk = band(FilterType::Pk, 1000.0, 0.0, 1.41);
        // kotlin.math.round rounds ties to even (unlike f64::round).
        assert_eq!(pk.with_adjusted_gain(3.25).gain, 3.0); // round(6.5) = 6
        assert_eq!(pk.with_adjusted_gain(3.75).gain, 4.0); // round(7.5) = 8
        assert_eq!(pk.with_adjusted_gain(0.25).gain, 0.0); // round(0.5) = 0
        assert_eq!(pk.with_adjusted_gain(-0.25).gain, 0.0); // round(-0.5) = -0.0
        assert_eq!(pk.with_adjusted_gain(2.24).gain, 2.0);
        assert_eq!(pk.with_adjusted_gain(2.26).gain, 2.5);
        assert_eq!(pk.with_adjusted_gain(-2.26).gain, -2.5);
        // Clamping to +/-30 dB.
        assert_eq!(pk.with_adjusted_gain(100.0).gain, 30.0);
        assert_eq!(pk.with_adjusted_gain(-100.0).gain, -30.0);
        assert_eq!(pk.with_adjusted_gain(30.4).gain, 30.0); // 30.5 clamped
        assert_eq!(pk.with_adjusted_gain(f64::INFINITY).gain, 30.0);
        // NaN, an unchanged gain and non-gain filter types leave the band
        // untouched.
        assert_eq!(pk.with_adjusted_gain(f64::NAN), pk);
        let with_gain = band(FilterType::Pk, 1000.0, 4.0, 1.41);
        assert_eq!(with_gain.with_adjusted_gain(4.0), with_gain);
        for filter_type in [FilterType::Lpq, FilterType::Hpq] {
            let pass = band(filter_type, 1000.0, 0.0, 0.707);
            assert_eq!(pass.with_adjusted_gain(6.0), pass);
        }
    }

    #[test]
    fn update_skips_disabled_and_out_of_range_bands() {
        let valid = band(FilterType::Pk, 1000.0, 6.0, 1.41);
        let low_pass = band(FilterType::Lpq, 500.0, 0.0, 0.707);
        let mut disabled = band(FilterType::Pk, 2000.0, 6.0, 1.41);
        disabled.enabled = false;

        let mut all_bands = vec![valid, low_pass, disabled];
        all_bands.extend([
            band(FilterType::Pk, 24000.0, 6.0, 1.41),  // at Nyquist
            band(FilterType::Pk, 30000.0, 6.0, 1.41),  // above Nyquist
            band(FilterType::Pk, 0.0, 6.0, 1.41),      // zero frequency
            band(FilterType::Pk, -100.0, 6.0, 1.41),   // negative frequency
            band(FilterType::Pk, f64::NAN, 6.0, 1.41), // NaN frequency
            band(FilterType::Pk, 1000.0, f64::NAN, 1.41),
            band(FilterType::Pk, 1000.0, f64::INFINITY, 1.41),
            band(FilterType::Pk, 1000.0, 6.0, 0.0), // q <= 0
            band(FilterType::Pk, 1000.0, 6.0, -1.0),
            band(FilterType::Pk, 1000.0, 6.0, f64::NAN),
            band(FilterType::Pk, 1000.0, 6.0, f64::INFINITY),
        ]);

        let mut full = eq_with(&profile_with(all_bands, 0.0));
        let mut reduced = eq_with(&profile_with(vec![valid, low_pass], 0.0));
        // Only the two valid bands may shape the response.
        for frequency in [100.0, 500.0, 1000.0, 5000.0, 20000.0] {
            assert_relative_close(
                full.response_db(frequency).unwrap(),
                reduced.response_db(frequency).unwrap(),
                1e-9,
            );
        }
        // ... and the sample processing must match bit-for-bit.
        for (i, sample) in [0.5, -0.25, 0.125, 0.0, 0.75, -0.5]
            .iter()
            .cycle()
            .take(64)
            .enumerate()
        {
            assert_eq!(
                full.process(*sample, 0),
                reduced.process(*sample, 0),
                "sample {i}"
            );
        }

        // A profile whose bands are all skipped leaves the equalizer
        // bypassable.
        let mut bypassable = eq_with(&profile_with(
            vec![
                disabled,
                band(FilterType::Pk, 24000.0, 6.0, 1.41),
                band(FilterType::Pk, 1000.0, 6.0, 0.0),
            ],
            0.0,
        ));
        assert!(bypassable.can_bypass_pcm16(0.0));
        assert_eq!(bypassable.process(0.3, 0), 0.3);
    }

    #[test]
    fn presets_match_the_kotlin_table() {
        assert_eq!(EqualizerPreset::ALL.len(), 11);
        let expected: [(EqualizerPreset, &str, [f64; 10]); 11] = [
            (EqualizerPreset::Flat, "FLAT", [0.0; 10]),
            (
                EqualizerPreset::Commute,
                "COMMUTE",
                [-2.0, 0.0, 2.0, 1.5, 3.0, 4.0, 3.5, 2.5, 2.0, 1.5],
            ),
            (
                EqualizerPreset::Bass,
                "BASS",
                [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            ),
            (
                EqualizerPreset::Treble,
                "TREBLE",
                [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0],
            ),
            (
                EqualizerPreset::Vocal,
                "VOCAL",
                [-3.0, -2.0, -1.0, 0.0, 2.0, 3.0, 3.0, 1.0, 0.0, -1.0],
            ),
            (
                EqualizerPreset::Pop,
                "POP",
                [1.5, 3.0, 3.5, 2.0, 0.0, -0.5, 1.0, 2.5, 3.5, 2.5],
            ),
            (
                EqualizerPreset::Rock,
                "ROCK",
                [4.0, 3.0, 1.0, -1.0, -2.0, -1.0, 1.0, 2.0, 3.0, 4.0],
            ),
            (
                EqualizerPreset::Electronic,
                "ELECTRONIC",
                [5.0, 4.5, 2.5, 0.0, -1.0, 1.0, 1.5, 3.0, 4.5, 4.0],
            ),
            (
                EqualizerPreset::Acoustic,
                "ACOUSTIC",
                [2.0, 2.5, 1.5, 0.0, 1.0, 2.0, 2.5, 2.5, 2.0, 1.5],
            ),
            (
                EqualizerPreset::Loudness,
                "LOUDNESS",
                [4.5, 3.5, 1.5, 0.0, -0.5, 0.0, 1.0, 2.0, 3.5, 4.5],
            ),
            (
                EqualizerPreset::VShape,
                "V_SHAPE",
                [5.0, 4.0, 2.0, 0.0, -2.0, -2.0, 0.0, 2.0, 4.0, 5.0],
            ),
        ];
        for (preset, kotlin_name, gains) in expected {
            assert_eq!(preset.kotlin_name(), kotlin_name);
            assert_eq!(preset.gains(), &gains);
            assert_eq!(
                preset.profile_id(),
                format!("preset_{}", kotlin_name.to_ascii_lowercase())
            );
        }
        assert_eq!(EqualizerPreset::Flat.profile_id(), "preset_flat");
        assert_eq!(EqualizerPreset::VShape.profile_id(), "preset_v_shape");

        // presetProfile: 10 logarithmic bands with the preset gains.
        let reference_bands =
            create_equalizer_bands(10, MIN_EQUALIZER_FREQUENCY, MAX_EQUALIZER_FREQUENCY).unwrap();
        for (preset, _, gains) in expected {
            let profile = preset.profile("My Preset");
            assert_eq!(profile.id, preset.profile_id());
            assert_eq!(profile.name, "My Preset");
            assert_eq!(profile.source, "preset");
            assert_eq!(profile.preamp, 0.0);
            assert_eq!(profile.output_gain_db, Some(0.0));
            assert_eq!(profile.bands.len(), 10);
            for (band, (reference, gain)) in profile
                .bands
                .iter()
                .zip(reference_bands.iter().zip(gains.iter()))
            {
                assert_eq!(band.frequency, reference.frequency);
                assert_eq!(band.q, reference.q);
                assert_eq!(band.gain, *gain);
                assert_eq!(band.filter_type, FilterType::Pk);
                assert!(band.enabled);
            }
        }
    }

    #[test]
    fn create_equalizer_bands_spaces_logarithmically() {
        let bands = create_equalizer_bands(10, 20.0, 20000.0).unwrap();
        assert_eq!(bands.len(), 10);
        // Independent reference: ratio = (20000/20)^(1/10), f_i = 20*ratio^(i+0.5).
        let expected_frequencies = [
            28.250750892455088,
            56.36765862528908,
            112.46826503806984,
            224.40369086039277,
            447.74422771366807,
            893.3671843019266,
            1782.5018762674918,
            3556.5588200778475,
            7096.267784671513,
            14158.915687682767,
        ];
        for (band, expected) in bands.iter().zip(expected_frequencies.iter()) {
            assert_relative_close(band.frequency, *expected, 1e-9);
            assert_relative_close(band.q, 1.4192615588654356, 1e-12);
            assert_eq!(band.gain, 0.0);
            assert_eq!(band.filter_type, FilterType::Pk);
            assert!(band.enabled);
        }
        assert!(bands
            .windows(2)
            .all(|pair| pair[0].frequency < pair[1].frequency));
        assert!(bands
            .iter()
            .all(|b| b.frequency > 20.0 && b.frequency < 20000.0));

        // Kotlin `require` failures map to Err.
        assert!(create_equalizer_bands(0, 20.0, 20000.0).is_err());
        assert!(create_equalizer_bands(21, 20.0, 20000.0).is_err());
        assert!(create_equalizer_bands(10, 0.0, 20000.0).is_err());
        assert!(create_equalizer_bands(10, -20.0, 20000.0).is_err());
        assert!(create_equalizer_bands(10, 20000.0, 20.0).is_err());
        assert!(create_equalizer_bands(10, 20.0, 20.0).is_err());
        assert!(create_equalizer_bands(10, f64::NAN, 20000.0).is_err());
        assert!(create_equalizer_bands(10, 20.0, f64::INFINITY).is_err());
    }

    #[test]
    fn with_adjusted_band_clamps_frequency_between_neighbours() {
        let profile = EqualizerProfile::new(
            "p",
            "P",
            vec![
                band(FilterType::Pk, 100.0, 0.0, 1.41),
                band(FilterType::Pk, 1000.0, 0.0, 1.41),
                band(FilterType::Pk, 10000.0, 0.0, 1.41),
            ],
        );

        // Free move inside the neighbour window, gain rounded to 0.5 dB.
        let adjusted = profile.with_adjusted_band(1, 3.25, 500.0, 20000.0).unwrap();
        assert_eq!(adjusted.bands[1].frequency, 500.0);
        assert_eq!(adjusted.bands[1].gain, 3.0);
        assert_eq!(adjusted.bands[0], profile.bands[0]);
        assert_eq!(adjusted.bands[2], profile.bands[2]);

        // Clamped to one Hz above the lower neighbour / below the upper one.
        let adjusted = profile.with_adjusted_band(1, 0.0, 50.0, 20000.0).unwrap();
        assert_eq!(adjusted.bands[1].frequency, 101.0);
        let adjusted = profile
            .with_adjusted_band(1, 0.0, 20000.0, 20000.0)
            .unwrap();
        assert_eq!(adjusted.bands[1].frequency, 9999.0);
        // The outer bands clamp to the range bounds.
        let adjusted = profile.with_adjusted_band(0, 0.0, 5.0, 20000.0).unwrap();
        assert_eq!(adjusted.bands[0].frequency, 20.0);
        let adjusted = profile
            .with_adjusted_band(2, 0.0, 30000.0, 20000.0)
            .unwrap();
        assert_eq!(adjusted.bands[2].frequency, 20000.0);
        // A lower max_frequency clamps there.
        let adjusted = profile
            .with_adjusted_band(2, 0.0, 30000.0, 15000.0)
            .unwrap();
        assert_eq!(adjusted.bands[2].frequency, 15000.0);

        // Closely spaced imported filters are not moved apart.
        let close = EqualizerProfile::new(
            "p",
            "P",
            vec![
                band(FilterType::Pk, 100.0, 0.0, 1.41),
                band(FilterType::Pk, 100.5, 0.0, 1.41),
            ],
        );
        let adjusted = close.with_adjusted_band(1, 0.0, 50.0, 20000.0).unwrap();
        assert_eq!(adjusted.bands[1].frequency, 100.5);
        assert_eq!(adjusted, close);

        // Unchanged cases return the profile as-is.
        let mut disabled = band(FilterType::Pk, 1000.0, 0.0, 1.41);
        disabled.enabled = false;
        let profile = EqualizerProfile::new("p", "P", vec![disabled]);
        assert_eq!(
            profile.with_adjusted_band(0, 6.0, 500.0, 20000.0).unwrap(),
            profile
        );
        // Old frequency outside the allowed range.
        let profile = EqualizerProfile::new("p", "P", vec![band(FilterType::Pk, 10.0, 0.0, 1.41)]);
        assert_eq!(
            profile.with_adjusted_band(0, 6.0, 500.0, 20000.0).unwrap(),
            profile
        );
        // NaN target frequency.
        let profile =
            EqualizerProfile::new("p", "P", vec![band(FilterType::Pk, 1000.0, 0.0, 1.41)]);
        assert_eq!(
            profile
                .with_adjusted_band(0, 6.0, f64::NAN, 20000.0)
                .unwrap(),
            profile
        );
        // No-op adjustment returns the profile as-is.
        let profile =
            EqualizerProfile::new("p", "P", vec![band(FilterType::Pk, 1000.0, 2.0, 1.41)]);
        assert_eq!(
            profile.with_adjusted_band(0, 2.0, 1000.0, 20000.0).unwrap(),
            profile
        );
        // Kotlin `require`/index failures map to Err.
        assert!(profile.with_adjusted_band(0, 6.0, 500.0, 10.0).is_err());
        assert!(profile.with_adjusted_band(0, 6.0, 500.0, 30000.0).is_err());
        assert!(profile.with_adjusted_band(5, 6.0, 500.0, 20000.0).is_err());
    }

    #[test]
    fn bands_by_frequency_sorts_stably() {
        let profile = EqualizerProfile::new(
            "p",
            "P",
            vec![
                band(FilterType::Pk, 1000.0, 1.0, 1.41),
                band(FilterType::Pk, 100.0, 2.0, 1.41),
                band(FilterType::Pk, 1000.0, 3.0, 1.41),
                band(FilterType::Pk, 500.0, 4.0, 1.41),
            ],
        );
        let ordered = profile.bands_by_frequency();
        let indices: Vec<usize> = ordered.iter().map(|(index, _)| *index).collect();
        // Equal frequencies keep their original order (stable sort).
        assert_eq!(indices, vec![1, 3, 0, 2]);
        let frequencies: Vec<f64> = ordered.iter().map(|(_, band)| band.frequency).collect();
        assert_eq!(frequencies, vec![100.0, 500.0, 1000.0, 1000.0]);
    }

    #[test]
    fn parse_parametric_eq_reads_autoeq_text() {
        let content = "\u{FEFF}Preamp: -6.0 dB\n\
             Filter 1: ON PK Fc 100 Hz Gain 3.0 dB Q 1.41\n\
             Filter 2: ON LSC Fc 200 Hz Gain -2.5 dB\n\
             Filter 3: ON HP Fc 30 Hz Q 0.707\n\
             Filter 4: OFF PK Fc 1000 Hz Gain 9.0 dB Q 1.0\n";
        let (preamp, bands) = parse_parametric_eq(content).unwrap();
        assert_eq!(preamp, -6.0);
        assert_eq!(bands.len(), 3); // the OFF filter is skipped
        assert_eq!(bands[0], band(FilterType::Pk, 100.0, 3.0, 1.41));
        // A shelf without Q uses the cookbook S=1 slope (Q 0.707).
        assert_eq!(bands[1], band(FilterType::Lsc, 200.0, -2.5, 0.707));
        // Pass filters carry no gain.
        assert_eq!(bands[2], band(FilterType::Hpq, 30.0, 0.0, 0.707));

        // Case-insensitive keys and the PEQ/LS/HS/LP aliases.
        let content = "preamp: 1.5\n\
             filter 1: on peq fc 440 hz gain -1.0 db q 2.0\n\
             Filter 2: ON LS Fc 100 Hz Gain 2.0 dB Q 0.5\n\
             Filter 3: ON HS Fc 5000 Hz Gain 1.0 dB\n\
             Filter 4: ON LP Fc 12000 Hz\n";
        let (preamp, bands) = parse_parametric_eq(content).unwrap();
        assert_eq!(preamp, 1.5);
        assert_eq!(bands.len(), 4);
        assert_eq!(bands[0], band(FilterType::Pk, 440.0, -1.0, 2.0));
        assert_eq!(bands[1], band(FilterType::Lsc, 100.0, 2.0, 0.5));
        assert_eq!(bands[2], band(FilterType::Hsc, 5000.0, 1.0, 0.707));
        assert_eq!(bands[3], band(FilterType::Lpq, 12000.0, 0.0, 0.707));

        // Unusable input yields None, like the Kotlin null return.
        assert!(parse_parametric_eq("").is_none());
        assert!(parse_parametric_eq("Preamp: -6.0 dB\n").is_none()); // no bands
        assert!(
            parse_parametric_eq("Preamp: abc\nFilter 1: ON PK Fc 100 Hz Gain 3.0 dB Q 1.0\n")
                .is_none()
        ); // unparseable preamp
        assert!(parse_parametric_eq(
            "Preamp: -60.0\nFilter 1: ON PK Fc 100 Hz Gain 3.0 dB Q 1.0\n"
        )
        .is_none()); // preamp out of range
        assert!(parse_parametric_eq("Filter 1: ON PK Fc 100 Hz Gain 31.0 dB Q 1.0\n").is_none());
        assert!(parse_parametric_eq("Filter 1: ON PK Fc 0.5 Hz Gain 3.0 dB Q 1.0\n").is_none());
        assert!(parse_parametric_eq("Filter 1: ON PK Fc 100 Hz Gain 3.0 dB Q 21.0\n").is_none());
        assert!(parse_parametric_eq("Filter 1: ON PK Fc 100 Hz Gain 3.0 dB Q 0.0\n").is_none());
        assert!(parse_parametric_eq("Filter 1: ON PK Fc 100 Hz Q 1.0\n").is_none()); // no gain
                                                                                     // More than MAX_EQUALIZER_BANDS bands.
        let many: String = (1..=21)
            .map(|i| format!("Filter {i}: ON PK Fc {} Hz Gain 1.0 dB Q 1.0\n", 100 * i))
            .collect();
        assert!(parse_parametric_eq(&many).is_none());
    }

    #[test]
    fn process_impulse_response_matches_reference_recurrence() {
        // Hardcoded impulse response from the independent RBJ reference
        // coefficients (see PK_REFERENCE).
        let expected = [
            1.0315779106167673,
            0.060628835048850416,
            0.055253918031398896,
            0.0493046605332319,
            0.042916071886410764,
            0.03622187278318949,
            0.029352361644541844,
            0.022432473079516235,
        ];
        let mut eq = eq_with(&profile_with(
            vec![band(FilterType::Pk, 1000.0, 6.0, 1.41)],
            0.0,
        ));
        for (i, expected) in expected.iter().enumerate() {
            let input = if i == 0 { 1.0 } else { 0.0 };
            assert_relative_close(eq.process(input, 0), *expected, 1e-9);
        }

        // Cross-check over 32 samples with a recurrence computed inside the
        // test from the reference coefficients.
        let (b0, b1, b2, a1, a2) = (
            PK_REFERENCE[0],
            PK_REFERENCE[1],
            PK_REFERENCE[2],
            PK_REFERENCE[3],
            PK_REFERENCE[4],
        );
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        let mut eq = eq_with(&profile_with(
            vec![band(FilterType::Pk, 1000.0, 6.0, 1.41)],
            0.0,
        ));
        for i in 0..32 {
            let x = if i == 0 { 1.0 } else { 0.0 };
            let y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
            x2 = x1;
            x1 = x;
            y2 = y1;
            y1 = y;
            assert_relative_close(eq.process(x, 0), y, 1e-9);
        }
    }

    #[test]
    fn process_pcm16_impulse_response_matches_reference() {
        let mut eq = eq_with(&profile_with(
            vec![band(FilterType::Pk, 1000.0, 6.0, 1.41)],
            0.0,
        ));
        let mut samples = [0i16; 16];
        samples[0] = 16384; // 0.5 full scale
        let samples_len = samples.len();
        eq.process_pcm16(&mut samples, samples_len, 0.0);
        // End-to-end reference values (filter + idle limiter + Kotlin
        // roundToInt) from the independent computation.
        let expected = [
            16901, 993, 905, 808, 703, 593, 481, 368, 255, 146, 41, -58, -149, -233, -307, -371,
        ];
        assert_eq!(samples, expected);
        assert_eq!(eq.gain_reduction_db(), 0.0);
    }

    #[test]
    fn process_keeps_channels_independent() {
        let profile = profile_with(vec![band(FilterType::Pk, 1000.0, 6.0, 1.41)], 0.0);

        // Per-sample path: channel state is separate.
        let mut eq = ParametricEqualizer::new(SR, 2).unwrap();
        assert!(eq.update(Some(&profile)));
        let _ = eq.process(1.0, 0); // impulse on channel 0
        assert_eq!(eq.process(0.0, 1), 0.0); // channel 1 still has zero state
        assert!(eq.process(0.0, 0) != 0.0); // channel 0 rings on

        // Buffer path: an interleaved stereo run with an impulse on the left
        // channel matches the mono run on the left and stays silent on the
        // right.
        let mut stereo = [0i16; 32];
        stereo[0] = 16384;
        let mut stereo_eq = ParametricEqualizer::new(SR, 2).unwrap();
        assert!(stereo_eq.update(Some(&profile)));
        let stereo_len = stereo.len();
        stereo_eq.process_pcm16(&mut stereo, stereo_len, 0.0);

        let mut mono = [0i16; 16];
        mono[0] = 16384;
        let mut mono_eq = ParametricEqualizer::new(SR, 1).unwrap();
        assert!(mono_eq.update(Some(&profile)));
        let mono_len = mono.len();
        mono_eq.process_pcm16(&mut mono, mono_len, 0.0);

        for frame in 0..16 {
            assert_eq!(stereo[2 * frame + 1], 0, "right channel frame {frame}");
            assert_eq!(stereo[2 * frame], mono[frame], "left channel frame {frame}");
        }
    }

    #[test]
    fn preamp_scales_processing_and_response() {
        let mut eq = eq_with(&profile_with(vec![], 6.0));
        // 10^(6/20) = 1.9952623149688795.
        assert_relative_close(eq.process(0.5, 0), 0.9976311574844398, 1e-9);
        assert_relative_close(eq.response_db(1000.0).unwrap(), 6.0, 1e-9);
        assert!(!eq.can_bypass_pcm16(0.0)); // a preamp blocks the bypass

        let mut samples = [1000i16; 8];
        let samples_len = samples.len();
        eq.process_pcm16(&mut samples, samples_len, 0.0);
        // round(1000 * 10^(6/20)) = round(1995.26...) = 1995, limiter idle.
        assert_eq!(samples, [1995; 8]);
        assert_eq!(eq.gain_reduction_db(), 0.0);
    }

    #[test]
    fn low_pass_attenuates_high_frequency_sine_and_passes_dc() {
        let profile = profile_with(vec![band(FilterType::Lpq, 500.0, 0.0, 0.707)], 0.0);
        let mut eq = eq_with(&profile);
        // 5 kHz sine (ten times the cutoff) with amplitude 0.5.
        let mut peak = 0.0f64;
        for i in 0..48000 {
            let x = 0.5 * (2.0 * PI * 5000.0 * i as f64 / 48000.0).sin();
            let y = eq.process(x, 0);
            if i >= 46000 {
                peak = peak.max(y.abs());
            }
        }
        // Reference: |H(5 kHz)| = -40.63 dB, so the amplitude drops to ~0.005.
        assert!(peak < 0.01, "peak {peak}");
        assert_relative_close(eq.response_db(5000.0).unwrap(), -40.63030211459865, 1e-6);

        // DC passes with unity gain.
        let mut eq = eq_with(&profile);
        let mut y = 0.0;
        for _ in 0..20000 {
            y = eq.process(0.5, 0);
        }
        assert_relative_close(y, 0.5, 1e-6);
    }

    #[test]
    fn limiter_engages_on_sustained_overload() {
        // Identity configuration: the unity float bypass applies only while
        // every sample stays within full scale.
        let mut eq = ParametricEqualizer::new(SR, 1).unwrap();
        assert!(eq.can_bypass_unity_float(0.0));
        let mut in_range = [0.5f32, -0.5, 0.25];
        let in_range_len = in_range.len();
        eq.process_pcm_float(&mut in_range, in_range_len, 0.0);
        assert_eq!(in_range, [0.5, -0.5, 0.25]); // bypassed untouched
        assert_eq!(eq.gain_reduction_db(), 0.0);

        // Constant 2.0 input: isolated overshoot is saturated continuously;
        // after the 5 ms sustain window the limiter holds the 0.98 ceiling.
        let mut samples = [2.0f32; 1000];
        let samples_len = samples.len();
        eq.process_pcm_float(&mut samples, samples_len, 0.0);
        assert_eq!(samples[0], 1.0); // saturateOvershoot(2.0) = 1.02, clamped
        assert_eq!(samples[24], 1.0); // still before the sustain window
        assert_eq!(samples[25], 0.98); // first sustained frame (reference)
        assert_eq!(samples[999], 0.98);
        assert!(samples.iter().all(|s| (-1.0..=1.0).contains(s)));
        // -20*log10(0.98/2.0) from the independent limiter simulation.
        assert_relative_close(eq.gain_reduction_db(), 6.196078399429727, 1e-6);

        // The engaged limiter blocks the bypass until it is reset.
        assert!(!eq.can_bypass_pcm16(0.0));
        assert!(!eq.can_bypass_unity_float(0.0));
        eq.reset();
        assert!(eq.can_bypass_pcm16(0.0));
        assert!(eq.can_bypass_unity_float(0.0));
        assert_eq!(eq.gain_reduction_db(), 0.0);
    }

    #[test]
    fn limiter_soft_clips_boosted_pcm16() {
        // +12 dB preamp drives full-scale PCM16 into the limiter
        // (non-identity path with the soft clipper).
        let mut eq = eq_with(&profile_with(vec![], 12.0));
        let mut samples = [32767i16; 64];
        let samples_len = samples.len();
        eq.process_pcm16(&mut samples, samples_len, 0.0);
        // Before the sustain window the soft clipper pins the output at full
        // scale; once sustained, the limiter gain settles at ~31519
        // (independent reference simulation).
        assert!(samples[..25].iter().all(|s| *s == 32767));
        assert!(samples[25..].iter().all(|s| *s == 31519));
        assert_relative_close(eq.gain_reduction_db(), 12.175213409789723, 1e-6);
    }

    #[test]
    fn bypass_flags_reflect_configuration() {
        let mut eq = ParametricEqualizer::new(SR, 1).unwrap();
        assert!(eq.can_bypass_pcm16(0.0));
        assert!(eq.can_bypass_unity_float(0.0));
        assert!(!eq.can_bypass_pcm16(1.0)); // output gain != 0
        assert!(!eq.update(None)); // no profile -> false

        // An active band blocks the bypass, an identity-only profile keeps it.
        assert!(eq.update(Some(&profile_with(
            vec![band(FilterType::Pk, 1000.0, 6.0, 1.41)],
            0.0
        ))));
        assert!(!eq.can_bypass_pcm16(0.0));
        assert!(eq.update(Some(&profile_with(
            vec![band(FilterType::Pk, 1000.0, 0.0, 1.41)],
            0.0
        ))));
        assert!(eq.can_bypass_pcm16(0.0));
        // A preamp blocks it; removing the profile restores it.
        assert!(eq.update(Some(&profile_with(vec![], 6.0))));
        assert!(!eq.can_bypass_pcm16(0.0));
        assert!(!eq.update(None)); // null profile -> false, but it is applied
        assert!(eq.can_bypass_pcm16(0.0));
    }

    #[test]
    fn update_reports_whether_a_profile_is_set() {
        let mut eq = ParametricEqualizer::new(SR, 1).unwrap();
        assert!(!eq.update(None));
        let profile = profile_with(vec![], 0.0);
        assert!(eq.update(Some(&profile)));
        assert!(eq.update(Some(&profile))); // an equal profile still reports true
        assert!(!eq.update(None));
    }

    #[test]
    fn invalid_arguments_are_rejected() {
        assert!(ParametricEqualizer::new(0, 1).is_err());
        assert!(ParametricEqualizer::new(48000, 0).is_err());
        assert!(ParametricEqualizer::with_buffer_frames(0, 1, 100).is_err());
        let eq = ParametricEqualizer::new(SR, 1).unwrap();
        assert!(eq.response_db(-1.0).is_err());
        assert!(eq.response_db(24000.5).is_err());
        assert!(eq.response_db(f64::NAN).is_err());
        assert!(eq.response_db(0.0).is_ok());
        assert!(eq.response_db(24000.0).is_ok());
    }

    #[test]
    fn equalizer_configuration_identity() {
        let without_profile = EqualizerConfiguration {
            profile: None,
            preamp_db: 0.0,
        };
        assert!(without_profile.is_identity());
        let with_preamp = EqualizerConfiguration {
            profile: None,
            preamp_db: 3.0,
        };
        assert!(!with_preamp.is_identity());
        let flat = EqualizerConfiguration {
            profile: Some(profile_with(
                vec![band(FilterType::Pk, 1000.0, 0.0, 1.41)],
                0.0,
            )),
            preamp_db: 0.0,
        };
        assert!(flat.is_identity());
        let active = EqualizerConfiguration {
            profile: Some(profile_with(
                vec![band(FilterType::Pk, 1000.0, 6.0, 1.41)],
                0.0,
            )),
            preamp_db: 0.0,
        };
        assert!(!active.is_identity());
        let profile_preamp = EqualizerConfiguration {
            profile: Some(profile_with(vec![], 6.0)),
            preamp_db: 0.0,
        };
        assert!(!profile_preamp.is_identity());
        // A pass filter is never identity, even with gain 0.
        let pass = EqualizerConfiguration {
            profile: Some(profile_with(
                vec![band(FilterType::Lpq, 1000.0, 0.0, 0.707)],
                0.0,
            )),
            preamp_db: 0.0,
        };
        assert!(!pass.is_identity());
    }

    #[test]
    fn out_of_range_indices_do_not_panic() {
        // Kotlin throws for channel >= channelCount and count > samples.size;
        // the port stays panic-free (documented deviation).
        let mut eq = eq_with(&profile_with(
            vec![band(FilterType::Pk, 1000.0, 6.0, 1.41)],
            6.0,
        ));
        assert_relative_close(eq.process(0.5, 5), 0.5 * 10.0f64.powf(6.0 / 20.0), 1e-9);

        let mut samples = [1000i16; 4];
        eq.process_pcm16(&mut samples, 100, 0.0); // clamped to 4
        let mut reference = [1000i16; 4];
        let mut eq2 = eq_with(&profile_with(
            vec![band(FilterType::Pk, 1000.0, 6.0, 1.41)],
            6.0,
        ));
        eq2.process_pcm16(&mut reference, 4, 0.0);
        assert_eq!(samples, reference);
    }
}
