//! Tonal palettes, core palettes, color scoring and image quantization,
//! ported from Google's `material-color-utilities` (Java) at revision
//! **bd811e4ca2ab94c4ce3cadc89c19b1820b9704b3** — the revision pinned by
//! MaterialKolor 6.1.0, which Metrolist uses for Dynamic Color (SPEC_2025).
//! This is slice 2a of the theme port: the palette/score/quantizer
//! foundation that scheme generation builds on, on top of the slice-1 color
//! core in [`crate::theme::color`].
//!
//! Sources (all at that revision, under `/tmp/mcu-upstream-java/java/`):
//!
//! - `palettes/TonalPalette.java` — ported 1:1 as [`TonalPalette`],
//!   including the key-color binary search (`TonalPalette.KeyColor`), the
//!   tone cache and the yellow-T99 averaging special case.
//! - `palettes/CorePalette.java` — ported as [`CorePalette`]; the Java
//!   fields `a1/a2/a3/n1/n2/error` map to this port's
//!   `primary/secondary/tertiary/neutral/neutral_variant/error` (API
//!   contract with the scheme slice). `palettes/CorePalettes.java` is only
//!   a plain container of five `TonalPalette`s and needs no port.
//! - `score/Score.java` — ported as [`Score`].
//! - `quantize/QuantizerCelebi.java` — ported as [`QuantizerCelebi`]. At
//!   this revision Celebi delegates to `QuantizerWu` (histogram/cube-cutting
//!   initializer) and `QuantizerWsmeans` (weighted square means k-means);
//!   both are ported here as private implementation details together with
//!   `QuantizerMap`, `QuantizerResult`, `PointProvider`/`PointProviderLab`
//!   and an exact port of the `java.util.Random(0x42688)` PRNG that
//!   Wsmeans uses for its initial assignment.
//!
//! The golden values in the tests come from (a) the MaterialKolor
//! cross-implementation test suites at the same revision
//! (`tools/mcu-upstream/src/test/java/palettes/TonalPaletteTest.kt`,
//! `CorePaletteTest.kt`, `score/ScoreTest.kt`,
//! `quantize/QuantizerCelebiTest.kt`), (b) the MaterialKolor conformance
//! golden data
//! (`material-color-utilities/src/commonTest/kotlin/com/materialkolor/conformance/UpstreamQuantizerGoldenData.kt`),
//! and (c) full-precision dumps of the pinned Java reference implementation
//! itself for exactly the scenarios those tests exercise (the Kotlin tests
//! mostly compare two implementations and contain no literal expected
//! values). The Java dumps were cross-checked against (b): the Java
//! reference reproduces `quantizerGoldenEntries`/`quantizerGoldenScores`
//! bit-for-bit, so Kotlin and Java agree on these inputs. No expected value
//! was ever computed with the code under test.
//!
//! # Ported API
//!
//! - [`TonalPalette`]: `from_int`, `from_hct`, `from_hue_and_chroma`,
//!   `tone`, `hct`, plus the `hue`/`chroma`/`key_color` accessors.
//! - [`CorePalette`]: `of`, `from_hct`, `content_of` and the six public
//!   palette fields.
//! - [`Score`]: `score` (best ARGB, Java's `score(map)` defaults) and
//!   `score_with` (the full `score(map, desired, fallback, filter)`
//!   overload).
//! - [`QuantizerCelebi`]: `quantize(pixels, max_colors)` returning a
//!   [`QuantizerResult`] (insertion-ordered color→population entries,
//!   mirroring Java's `LinkedHashMap` semantics).
//!
//! # Documented deviations from the Java original
//!
//! - ARGB colors are `u32` (`0xAARRGGBB`) instead of Java's signed `int`;
//!   bit patterns are identical.
//! - [`TonalPalette::tone`] takes `f64` (API contract) where Java has
//!   `tone(int)`. For integer-valued tones the behavior is identical to
//!   Java, including the cache and the yellow-T99 special case; non-integer
//!   tones (inexpressible in Java) go through `Hct.from(hue, chroma, tone)`
//!   like any other tone. The cache is keyed by the tone's bit pattern
//!   instead of Java's `Integer` keys.
//! - Java's stateful `HashMap` tone cache ("intended for use in a single
//!   thread") is guarded by a `Mutex` here so that [`TonalPalette`] stays
//!   `Send + Sync`; the cached values are pure functions of the tone, so
//!   concurrent misses are benign. [`TonalPalette`] additionally implements
//!   `Clone` (copying the cache) for the scheme slice's
//!   `DynamicScheme::with_mode`; since the cache is pure memoization, a
//!   copy is semantically identical to Java's shared references.
//! - [`CorePalette`] uses the API-contract field names
//!   (`primary`…`neutral_variant`, `error`) for Java's
//!   `a1/a2/a3/n1/n2/error`. [`CorePalette::of`] mirrors Java's
//!   `CorePalette.of` (fixed accent/neutral chroma policy),
//!   [`CorePalette::content_of`] mirrors `contentOf`, and
//!   [`CorePalette::from_hct`] is added by the API contract (Java has no
//!   equivalent; it derives hue/chroma from the given `Hct` exactly like
//!   `of` does from `Hct.fromInt(argb)`). Java's class is `@Deprecated`.
//! - [`Score::score`] returns the single best color (first element of
//!   Java's result list, which always contains at least the fallback);
//!   [`Score::score_with`] mirrors the full four-argument overload.
//!   Inputs are insertion-ordered `&[(u32, u32)]` slices, mirroring the
//!   `LinkedHashMap` iteration order the Java tests use (iteration order
//!   affects tie-breaking in the stable sort).
//! - [`QuantizerResult`] exposes an insertion-ordered slice of
//!   `(argb, population)` pairs instead of Java's `Map<Integer, Integer>`;
//!   order is significant (it feeds [`Score`]) and matches Java's
//!   `LinkedHashMap` order.
//! - `QuantizerWu`, `QuantizerWsmeans`, `QuantizerMap` and
//!   `PointProviderLab` are public in Java but private implementation
//!   details of [`QuantizerCelebi`] here.
//! - Wsmeans quirks of the pinned revision are ported exactly:
//!   - The triangle-inequality skip check reads the *sorted* distance row
//!     (`distanceToIndexMatrix[previousClusterIndex][j].distance`) but the
//!     candidate distance is computed against `clusters[j]` — the cluster
//!     at sorted-row *position* `j`, not at the row entry's cluster index.
//!     This looks like an upstream bug but is the pinned behavior and is
//!     reproduced verbatim.
//!   - `java.util.Random(0x42688)` (48-bit LCG, `nextInt` with rejection
//!     sampling) is ported bit-exactly; the initial cluster assignment
//!     depends on it.
//!   - `Arrays.sort` on the `Distance` rows is stable; Rust's stable
//!     `sort_by` with `total_cmp` (which matches `Double.compare`
//!     semantics) reproduces it, including tie order.
//!   - The "additional clusters needed" loop has an *empty body* at this
//!     revision, so Java leaves those cluster slots `null` (NPE on use).
//!     The path is unreachable via [`QuantizerCelebi`] (there
//!     `cluster_count == starting_clusters.len()` always holds); this port
//!     fills such slots with `[0.0, 0.0, 0.0]` instead of crashing.
//!   - `indexMatrix` is computed but never read in Java and is omitted.
//! - Java `int` arithmetic that can overflow (histogram moments, variance
//!   numerators, population sums) is mirrored with wrapping `i32`
//!   operations; `Math.round`/`Math.floor` narrowing semantics follow the
//!   same helpers as [`crate::theme::color`] (duplicated here because they
//!   are private there).
//! - `max_colors == 0` panics (index out of bounds in the Wu cube array),
//!   mirroring the `ArrayIndexOutOfBoundsException` the Java reference
//!   throws in `QuantizerWu.createBoxes` for the same input.

// Golden-value literals in the tests are verbatim full-precision dumps of
// the Java reference implementation (revision bd811e4); clippy's
// excessive_precision suggestions would truncate them, and the constants
// must stay bit-identical to the upstream sources.
#![allow(clippy::excessive_precision)]

use std::collections::HashMap;
use std::sync::Mutex;

use crate::theme::color::{ColorUtils, Hct, MathUtils};

/// Java `Math.round(double)`: `floor(x + 0.5)` as a `long` (see the module
/// doc of [`crate::theme::color`] for the full semantics; duplicated here
/// because the helper is private there).
fn java_round_long(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

/// Java `Math.max(double, double)`: propagates NaN and considers +0.0
/// greater than -0.0.
fn java_max(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if b.is_nan() {
        return b;
    }
    if a == b {
        return if a.is_sign_positive() { a } else { b };
    }
    if a > b {
        a
    } else {
        b
    }
}

/// Java `Math.min(double, double)`: propagates NaN and considers -0.0
/// smaller than +0.0.
fn java_min(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if b.is_nan() {
        return b;
    }
    if a == b {
        return if a.is_sign_negative() { a } else { b };
    }
    if a < b {
        a
    } else {
        b
    }
}

/// A convenience class for retrieving colors that are constant in hue and
/// chroma, but vary in tone.
///
/// Ported from `palettes/TonalPalette.java`. Like the Java original, the
/// palette caches computed tones; the cache is behind a `Mutex` so the type
/// remains `Send + Sync` (see the module doc).
#[derive(Debug)]
pub struct TonalPalette {
    hue: f64,
    chroma: f64,
    key_color: Hct,
    cache: Mutex<HashMap<u64, u32>>,
}

impl TonalPalette {
    /// Create tones using the HCT hue and chroma from a color.
    ///
    /// * `argb`: ARGB representation of a color.
    /// * Returns tones matching that color's hue and chroma.
    pub fn from_int(argb: u32) -> TonalPalette {
        Self::from_hct(&Hct::from_int(argb))
    }

    /// Create tones using a HCT color.
    ///
    /// * `hct`: HCT representation of a color.
    /// * Returns tones matching that color's hue and chroma.
    pub fn from_hct(hct: &Hct) -> TonalPalette {
        TonalPalette {
            hue: hct.hue(),
            chroma: hct.chroma(),
            key_color: *hct,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// Create tones from a defined HCT hue and chroma.
    ///
    /// The key color is computed with the same binary search as the Java
    /// original's `TonalPalette.KeyColor`.
    pub fn from_hue_and_chroma(hue: f64, chroma: f64) -> TonalPalette {
        let key_color = KeyColor::new(hue, chroma).create();
        TonalPalette {
            hue,
            chroma,
            key_color,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// Create an ARGB color with the HCT hue and chroma of this palette and
    /// the provided HCT tone.
    ///
    /// * `tone`: HCT tone, measured from 0 to 100.
    ///
    /// Mirrors Java's `tone(int)` (generalized to `f64` per the API
    /// contract): results are cached, and for yellow hues tone 99 is the
    /// average of tones 98 and 100 (an upstream fix for the T99 gamut
    /// mapping). See the module doc for the `f64` deviation.
    pub fn tone(&self, tone: f64) -> u32 {
        let key = tone.to_bits();
        if let Some(&color) = self.cache.lock().unwrap().get(&key) {
            return color;
        }
        // Computed without holding the lock: the yellow-T99 case recurses
        // into tone(98)/tone(100), and the cached values are pure functions
        // of the tone, so concurrent duplicate computation is benign.
        let color = if tone == 99.0 && Hct::is_yellow(self.hue) {
            average_argb(self.tone(98.0), self.tone(100.0))
        } else {
            Hct::from(self.hue, self.chroma, tone).to_int()
        };
        self.cache.lock().unwrap().insert(key, color);
        color
    }

    /// Given a tone, use the hue and chroma of this palette to create a
    /// color, and return it as HCT.
    ///
    /// Mirrors Java's `getHct(double)`: for yellow hues tone 99 routes
    /// through `Hct.fromInt(tone(99))` so the averaged ARGB drives the
    /// result instead of a direct `Hct.from(hue, chroma, 99)`.
    pub fn hct(&self, tone: f64) -> Hct {
        if tone == 99.0 && Hct::is_yellow(self.hue) {
            Hct::from_int(self.tone(99.0))
        } else {
            Hct::from(self.hue, self.chroma, tone)
        }
    }

    /// The chroma of the tonal palette, in HCT. Ranges from 0 to ~130 (for
    /// the sRGB gamut).
    pub fn chroma(&self) -> f64 {
        self.chroma
    }

    /// The hue of the tonal palette, in HCT. Ranges from 0 to 360.
    pub fn hue(&self) -> f64 {
        self.hue
    }

    /// The key color: the first tone, starting from T50, that matches the
    /// palette's chroma.
    pub fn key_color(&self) -> Hct {
        self.key_color
    }
}

impl Clone for TonalPalette {
    /// Clones the palette including its tone cache.
    ///
    /// Deviation from Java (which shares palette references): required by
    /// the scheme slice's `DynamicScheme::with_mode`. Because the cache is
    /// pure memoization of `tone()`, an independent copy holding the same
    /// cached values is semantically identical to sharing the reference.
    fn clone(&self) -> Self {
        TonalPalette {
            hue: self.hue,
            chroma: self.chroma,
            key_color: self.key_color,
            cache: Mutex::new(self.cache.lock().unwrap().clone()),
        }
    }
}

/// Java `TonalPalette.averageArgb`: channel-wise mean of two ARGB colors
/// with `Math.round((a + b) / 2f)` semantics (float division, half toward
/// +infinity), opaque alpha.
fn average_argb(argb1: u32, argb2: u32) -> u32 {
    let red1 = ((argb1 >> 16) & 0xFF) as i32;
    let green1 = ((argb1 >> 8) & 0xFF) as i32;
    let blue1 = (argb1 & 0xFF) as i32;
    let red2 = ((argb2 >> 16) & 0xFF) as i32;
    let green2 = ((argb2 >> 8) & 0xFF) as i32;
    let blue2 = (argb2 & 0xFF) as i32;
    // Java: Math.round((red1 + red2) / 2f) == (int) Math.floor(a + 0.5f)
    // with the division and the addition performed in float.
    let red = (((red1 + red2) as f32 / 2.0) + 0.5).floor() as i32;
    let green = (((green1 + green2) as f32 / 2.0) + 0.5).floor() as i32;
    let blue = (((blue1 + blue2) as f32 / 2.0) + 0.5).floor() as i32;
    (0xFF << 24)
        | (((red & 0xFF) as u32) << 16)
        | (((green & 0xFF) as u32) << 8)
        | (blue & 0xFF) as u32
}

/// Key color search, ported from `TonalPalette.KeyColor`: the key color is
/// the first tone, starting from T50, that can provide the requested chroma.
struct KeyColor {
    hue: f64,
    requested_chroma: f64,
    /// Cache that maps tone to max chroma to avoid duplicated HCT
    /// calculation.
    chroma_cache: HashMap<i32, f64>,
}

impl KeyColor {
    /// (`TonalPalette.KeyColor.MAX_CHROMA_VALUE`.)
    const MAX_CHROMA_VALUE: f64 = 200.0;

    fn new(hue: f64, requested_chroma: f64) -> KeyColor {
        KeyColor {
            hue,
            requested_chroma,
            chroma_cache: HashMap::new(),
        }
    }

    /// Creates a key color from a hue and a chroma. The key color is the
    /// first tone, starting from T50, matching the given hue and chroma.
    fn create(mut self) -> Hct {
        // Pivot around T50 because T50 has the most chroma available, on
        // average. Thus it is most likely to have a direct answer.
        const PIVOT_TONE: i32 = 50;
        const TONE_STEP_SIZE: i32 = 1;
        // Epsilon to accept values slightly higher than the requested chroma.
        const EPSILON: f64 = 0.01;

        // Binary search to find the tone that can provide a chroma that is
        // closest to the requested chroma.
        let mut lower_tone = 0i32;
        let mut upper_tone = 100i32;
        while lower_tone < upper_tone {
            let mid_tone = (lower_tone + upper_tone) / 2;
            let is_ascending =
                self.max_chroma(mid_tone) < self.max_chroma(mid_tone + TONE_STEP_SIZE);
            let sufficient_chroma = self.max_chroma(mid_tone) >= self.requested_chroma - EPSILON;

            if sufficient_chroma {
                // Either range [lowerTone, midTone] or [midTone, upperTone]
                // has the answer, so search in the range that is closer to
                // the pivot tone.
                if (lower_tone - PIVOT_TONE).abs() < (upper_tone - PIVOT_TONE).abs() {
                    upper_tone = mid_tone;
                } else {
                    if lower_tone == mid_tone {
                        return Hct::from(self.hue, self.requested_chroma, f64::from(lower_tone));
                    }
                    lower_tone = mid_tone;
                }
            } else if is_ascending {
                // As there is no sufficient chroma in the midTone, follow
                // the direction to the chroma peak.
                lower_tone = mid_tone + TONE_STEP_SIZE;
            } else {
                // Keep midTone for potential chroma peak.
                upper_tone = mid_tone;
            }
        }
        Hct::from(self.hue, self.requested_chroma, f64::from(lower_tone))
    }

    /// Finds the maximum chroma for a given tone.
    fn max_chroma(&mut self, tone: i32) -> f64 {
        if let Some(&chroma) = self.chroma_cache.get(&tone) {
            return chroma;
        }
        let chroma = Hct::from(self.hue, Self::MAX_CHROMA_VALUE, f64::from(tone)).chroma();
        self.chroma_cache.insert(tone, chroma);
        chroma
    }
}

/// An intermediate concept between the key color for a UI theme and a full
/// color scheme: six sets of tones generated from a source color.
///
/// Ported from `palettes/CorePalette.java` (which is `@Deprecated` upstream
/// in favor of `DynamicScheme`). The Java fields `a1`, `a2`, `a3`, `n1`,
/// `n2`, `error` map to this port's `primary`, `secondary`, `tertiary`,
/// `neutral`, `neutral_variant`, `error` per the API contract with the
/// scheme slice.
#[derive(Debug, Clone)]
pub struct CorePalette {
    /// Accent palette 1 (Java `a1`): source hue, `max(48, chroma)` chroma
    /// for [`CorePalette::of`].
    pub primary: TonalPalette,
    /// Accent palette 2 (Java `a2`): source hue, chroma 16 for `of`.
    pub secondary: TonalPalette,
    /// Accent palette 3 (Java `a3`): source hue + 60, chroma 24 for `of`.
    pub tertiary: TonalPalette,
    /// Neutral palette 1 (Java `n1`): source hue, chroma 4 for `of`.
    pub neutral: TonalPalette,
    /// Neutral palette 2 (Java `n2`): source hue, chroma 8 for `of`.
    pub neutral_variant: TonalPalette,
    /// Error palette: hue 25, chroma 84 (pinned by both Java factories).
    pub error: TonalPalette,
}

impl CorePalette {
    /// Create key tones from a color (Java `CorePalette.of`: fixed accent
    /// and neutral chroma policy).
    pub fn of(argb: u32) -> CorePalette {
        Self::from_hct(&Hct::from_int(argb))
    }

    /// Create key tones from an HCT color. Added by the API contract; uses
    /// the color's hue and chroma exactly like [`CorePalette::of`] does with
    /// `Hct.fromInt(argb)`.
    pub fn from_hct(hct: &Hct) -> CorePalette {
        Self::create(hct.hue(), hct.chroma(), false)
    }

    /// Create content key tones from a color (Java `CorePalette.contentOf`:
    /// accent chroma derived from the source, capped neutral chroma).
    pub fn content_of(argb: u32) -> CorePalette {
        let hct = Hct::from_int(argb);
        Self::create(hct.hue(), hct.chroma(), true)
    }

    fn create(hue: f64, chroma: f64, is_content: bool) -> CorePalette {
        let (primary, secondary, tertiary, neutral, neutral_variant) = if is_content {
            (
                TonalPalette::from_hue_and_chroma(hue, chroma),
                TonalPalette::from_hue_and_chroma(hue, chroma / 3.),
                TonalPalette::from_hue_and_chroma(hue + 60., chroma / 2.),
                TonalPalette::from_hue_and_chroma(hue, java_min(chroma / 12., 4.)),
                TonalPalette::from_hue_and_chroma(hue, java_min(chroma / 6., 8.)),
            )
        } else {
            (
                TonalPalette::from_hue_and_chroma(hue, java_max(48., chroma)),
                TonalPalette::from_hue_and_chroma(hue, 16.),
                TonalPalette::from_hue_and_chroma(hue + 60., 24.),
                TonalPalette::from_hue_and_chroma(hue, 4.),
                TonalPalette::from_hue_and_chroma(hue, 8.),
            )
        };
        CorePalette {
            primary,
            secondary,
            tertiary,
            neutral,
            neutral_variant,
            error: TonalPalette::from_hue_and_chroma(25., 84.),
        }
    }
}

/// Given a large set of colors, removes colors that are unsuitable for a UI
/// theme and ranks the rest based on suitability.
///
/// Ported from `score/Score.java`. Enables use of a high cluster count for
/// image quantization, thus ensuring colors aren't muddied, while curating
/// the high cluster count to a much smaller number of appropriate choices.
pub struct Score;

impl Score {
    /// (`Score.TARGET_CHROMA` — A1 chroma.)
    const TARGET_CHROMA: f64 = 48.;
    /// (`Score.WEIGHT_PROPORTION`.)
    const WEIGHT_PROPORTION: f64 = 0.7;
    /// (`Score.WEIGHT_CHROMA_ABOVE`.)
    const WEIGHT_CHROMA_ABOVE: f64 = 0.3;
    /// (`Score.WEIGHT_CHROMA_BELOW`.)
    const WEIGHT_CHROMA_BELOW: f64 = 0.1;
    /// (`Score.CUTOFF_CHROMA`.)
    const CUTOFF_CHROMA: f64 = 5.;
    /// (`Score.CUTOFF_EXCITED_PROPORTION`.)
    const CUTOFF_EXCITED_PROPORTION: f64 = 0.01;
    /// Fallback color of the Java `score(map)` overloads: Google Blue.
    const DEFAULT_FALLBACK_ARGB: u32 = 0xFF42_85F4;

    /// Returns the best-suited color (ARGB) for a UI theme.
    ///
    /// Mirrors Java's `score(map)` with its defaults (`desired` 4, fallback
    /// Google Blue `0xFF4285F4`, filtering enabled) and returns the first
    /// element of the result list — the most suitable color. The list always
    /// contains at least the fallback color.
    ///
    /// * `colors_to_population`: keys are colors, values how often the color
    ///   appears, in iteration order (mirrors the `LinkedHashMap` order the
    ///   Java tests use; order affects tie-breaking).
    pub fn score(colors_to_population: &[(u32, u32)]) -> u32 {
        // The result list is never empty (the fallback is appended when no
        // color was chosen), so indexing [0] is safe.
        Self::score_with(colors_to_population, 4, Self::DEFAULT_FALLBACK_ARGB, true)[0]
    }

    /// Ranks the colors based on suitability for being used for a UI theme.
    ///
    /// Mirrors Java's `score(map, desired, fallbackColorArgb, filter)`.
    ///
    /// * `colors_to_population`: keys are colors, values how often the color
    ///   appears, in iteration order (see [`Score::score`]).
    /// * `desired`: max count of colors to be returned.
    /// * `fallback_color_argb`: color returned if no other options are
    ///   available.
    /// * `filter`: whether to filter out undesirable combinations.
    ///
    /// Returns colors sorted by suitability, most suitable first. There is
    /// always at least one color returned; if all input colors were
    /// unsuitable, the fallback color is returned.
    pub fn score_with(
        colors_to_population: &[(u32, u32)],
        desired: usize,
        fallback_color_argb: u32,
        filter: bool,
    ) -> Vec<u32> {
        // Get the HCT color for each ARGB value, while finding the per-hue
        // count and total count.
        let mut colors_hct: Vec<Hct> = Vec::with_capacity(colors_to_population.len());
        let mut hue_population = [0i32; 360];
        let mut population_sum = 0.;
        for &(argb, population) in colors_to_population {
            let hct = Hct::from_int(argb);
            colors_hct.push(hct);
            // Java: (int) Math.floor(hct.getHue()) — a double→int narrowing
            // (saturating, NaN → 0), which Rust's `as i32` matches.
            let hue = hct.hue().floor() as i32;
            hue_population[hue as usize] =
                hue_population[hue as usize].wrapping_add(population as i32);
            population_sum += f64::from(population as i32);
        }

        // Hues with more usage in neighboring 30 degree slice get a larger
        // number.
        let mut hue_excited_proportions = [0f64; 360];
        for hue in 0..360i32 {
            let proportion = f64::from(hue_population[hue as usize]) / population_sum;
            let mut i = hue - 14;
            while i < hue + 16 {
                let neighbor_hue = MathUtils::sanitize_degrees_int(i);
                hue_excited_proportions[neighbor_hue as usize] += proportion;
                i += 1;
            }
        }

        // Scores each HCT color based on usage and chroma, while optionally
        // filtering out values that do not have enough chroma or usage.
        struct ScoredHct {
            hct: Hct,
            score: f64,
        }
        let mut scored_hcts: Vec<ScoredHct> = Vec::new();
        for hct in &colors_hct {
            // Java: MathUtils.sanitizeDegreesInt((int) Math.round(hue)) —
            // Math.round returns a long whose (int) narrowing wraps.
            let hue = MathUtils::sanitize_degrees_int(java_round_long(hct.hue()) as i32);
            let proportion = hue_excited_proportions[hue as usize];
            if filter
                && (hct.chroma() < Self::CUTOFF_CHROMA
                    || proportion <= Self::CUTOFF_EXCITED_PROPORTION)
            {
                continue;
            }

            let proportion_score = proportion * 100.0 * Self::WEIGHT_PROPORTION;
            let chroma_weight = if hct.chroma() < Self::TARGET_CHROMA {
                Self::WEIGHT_CHROMA_BELOW
            } else {
                Self::WEIGHT_CHROMA_ABOVE
            };
            let chroma_score = (hct.chroma() - Self::TARGET_CHROMA) * chroma_weight;
            let score = proportion_score + chroma_score;
            scored_hcts.push(ScoredHct { hct: *hct, score });
        }
        // Sorted so that colors with higher scores come first. Java's
        // Collections.sort is stable and compares with
        // Double.compare(entry2.score, entry1.score); Rust's sort_by is
        // stable and total_cmp matches Double.compare semantics.
        scored_hcts.sort_by(|a, b| b.score.total_cmp(&a.score));

        // Iterates through potential hue differences in degrees in order to
        // select the colors with the largest distribution of hues possible.
        // Starting at 90 degrees (maximum difference for 4 colors) then
        // decreasing down to a 15 degree minimum.
        let mut chosen_colors: Vec<Hct> = Vec::new();
        let mut difference_degrees = 90i32;
        while difference_degrees >= 15 {
            chosen_colors.clear();
            for entry in &scored_hcts {
                let hct = entry.hct;
                let mut has_duplicate_hue = false;
                for chosen_hct in &chosen_colors {
                    if MathUtils::difference_degrees(hct.hue(), chosen_hct.hue())
                        < f64::from(difference_degrees)
                    {
                        has_duplicate_hue = true;
                        break;
                    }
                }
                if !has_duplicate_hue {
                    chosen_colors.push(hct);
                }
                if chosen_colors.len() >= desired {
                    break;
                }
            }
            if chosen_colors.len() >= desired {
                break;
            }
            difference_degrees -= 1;
        }
        let mut colors = Vec::new();
        if chosen_colors.is_empty() {
            colors.push(fallback_color_argb);
        }
        for chosen_hct in &chosen_colors {
            colors.push(chosen_hct.to_int());
        }
        colors
    }
}

/// Represents the result of a quantizer run.
///
/// Ported from `quantize/QuantizerResult.java`. Instead of Java's
/// `Map<Integer, Integer>`, the entries are an insertion-ordered slice of
/// `(argb, population)` pairs — order is significant (it feeds [`Score`])
/// and matches Java's `LinkedHashMap` iteration order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuantizerResult {
    color_to_count: Vec<(u32, u32)>,
}

impl QuantizerResult {
    /// The quantized colors with their populations, in insertion order
    /// (Java's `colorToCount` entry set order).
    pub fn color_to_count(&self) -> &[(u32, u32)] {
        &self.color_to_count
    }

    /// The population of a quantized color, if present.
    pub fn get(&self, argb: u32) -> Option<u32> {
        self.color_to_count
            .iter()
            .find(|&&(color, _)| color == argb)
            .map(|&(_, count)| count)
    }

    /// Whether the result contains the given color.
    pub fn contains_key(&self, argb: u32) -> bool {
        self.color_to_count.iter().any(|&(color, _)| color == argb)
    }

    /// The number of quantized colors.
    pub fn len(&self) -> usize {
        self.color_to_count.len()
    }

    /// Whether the result contains no colors.
    pub fn is_empty(&self) -> bool {
        self.color_to_count.is_empty()
    }

    /// Iterates over the quantized colors in insertion order.
    pub fn keys(&self) -> impl Iterator<Item = u32> + '_ {
        self.color_to_count.iter().map(|&(color, _)| color)
    }
}

/// An insertion-ordered `u32 → u32` map mirroring the `LinkedHashMap`
/// semantics the Java quantizers rely on (iteration order = insertion
/// order, `put` on an existing key keeps its position).
#[derive(Debug, Default)]
struct OrderedMap {
    index: HashMap<u32, usize>,
    entries: Vec<(u32, u32)>,
}

impl OrderedMap {
    fn new() -> OrderedMap {
        OrderedMap::default()
    }

    fn get(&self, key: u32) -> Option<u32> {
        self.index.get(&key).map(|&i| self.entries[i].1)
    }

    fn contains_key(&self, key: u32) -> bool {
        self.index.contains_key(&key)
    }

    fn insert(&mut self, key: u32, value: u32) {
        if let Some(&i) = self.index.get(&key) {
            self.entries[i].1 = value;
        } else {
            self.index.insert(key, self.entries.len());
            self.entries.push((key, value));
        }
    }

    fn keys(&self) -> impl Iterator<Item = u32> + '_ {
        self.entries.iter().map(|&(key, _)| key)
    }

    fn entries(&self) -> &[(u32, u32)] {
        &self.entries
    }

    fn into_entries(self) -> Vec<(u32, u32)> {
        self.entries
    }
}

/// Bit-exact port of the `java.util.Random` PRNG (48-bit linear
/// congruential generator with `nextInt(bound)` rejection sampling), which
/// `QuantizerWsmeans` uses with seed `0x42688` for its initial cluster
/// assignment.
struct JavaRandom {
    seed: i64,
}

impl JavaRandom {
    /// (`Random`'s multiplier.)
    const MULTIPLIER: i64 = 0x5DEECE66D;
    /// (`Random`'s addend.)
    const ADDEND: i64 = 0xB;
    /// (`Random`'s 48-bit seed mask.)
    const MASK: i64 = (1i64 << 48) - 1;

    fn new(seed: i64) -> JavaRandom {
        // Random's initialScramble: (seed ^ multiplier) & mask.
        JavaRandom {
            seed: (seed ^ Self::MULTIPLIER) & Self::MASK,
        }
    }

    /// `Random.next(bits)`.
    fn next(&mut self, bits: u32) -> i32 {
        self.seed = (self
            .seed
            .wrapping_mul(Self::MULTIPLIER)
            .wrapping_add(Self::ADDEND))
            & Self::MASK;
        (self.seed >> (48 - bits)) as i32
    }

    /// `Random.nextInt(bound)`: power-of-two bounds use the multiply-shift
    /// path, others use modulo with rejection sampling on int overflow.
    fn next_int(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "bound must be positive");
        let mut r = self.next(31);
        let m = bound - 1;
        if (bound & m) == 0 {
            // Power of two: (int) ((bound * (long) r) >> 31).
            r = ((i64::from(bound) * i64::from(r)) >> 31) as i32;
        } else {
            // Java: for (int u = r; u - (r = u % bound) + m < 0; u = next(31));
            loop {
                let u = r;
                r = u % bound;
                if u.wrapping_sub(r).wrapping_add(m) >= 0 {
                    break;
                }
                r = self.next(31);
            }
        }
        r
    }
}

/// `PointProviderLab.fromInt`: ARGB → L*a*b* coordinates.
fn lab_from_int(argb: u32) -> [f64; 3] {
    ColorUtils::lab_from_argb(argb)
}

/// `PointProviderLab.toInt`: L*a*b* coordinates → ARGB.
fn int_from_lab(lab: [f64; 3]) -> u32 {
    ColorUtils::argb_from_lab(lab[0], lab[1], lab[2])
}

/// `PointProviderLab.distance`: squared CIE 1976 delta E (the square root
/// is unneeded for ordering).
fn lab_distance(one: [f64; 3], two: [f64; 3]) -> f64 {
    let d_l = one[0] - two[0];
    let d_a = one[1] - two[1];
    let d_b = one[2] - two[2];
    d_l * d_l + d_a * d_a + d_b * d_b
}

/// (`QuantizerWu.INDEX_BITS` — 5 bits of each 8-bit channel are used for
/// the histogram cube.)
const INDEX_BITS: i32 = 5;
/// (`QuantizerWu.INDEX_COUNT` — `(1 << INDEX_BITS) + 1`.)
const INDEX_COUNT: usize = 33;
/// (`QuantizerWu.TOTAL_SIZE` — `INDEX_COUNT³`.)
const TOTAL_SIZE: usize = 35937;

/// (`QuantizerWu.getIndex`.)
fn get_index(r: i32, g: i32, b: i32) -> usize {
    ((r << (INDEX_BITS * 2)) + (r << (INDEX_BITS + 1)) + r + (g << INDEX_BITS) + g + b) as usize
}

/// (`QuantizerWu.Box`.)
#[derive(Clone, Copy, Default)]
struct WuBox {
    r0: i32,
    r1: i32,
    g0: i32,
    g1: i32,
    b0: i32,
    b1: i32,
    vol: i32,
}

/// (`QuantizerWu.Direction`.)
#[derive(Clone, Copy)]
enum Direction {
    Red,
    Green,
    Blue,
}

/// (`QuantizerWu.volume`.)
fn volume(cube: &WuBox, moment: &[i32]) -> i32 {
    moment[get_index(cube.r1, cube.g1, cube.b1)]
        .wrapping_sub(moment[get_index(cube.r1, cube.g1, cube.b0)])
        .wrapping_sub(moment[get_index(cube.r1, cube.g0, cube.b1)])
        .wrapping_add(moment[get_index(cube.r1, cube.g0, cube.b0)])
        .wrapping_sub(moment[get_index(cube.r0, cube.g1, cube.b1)])
        .wrapping_add(moment[get_index(cube.r0, cube.g1, cube.b0)])
        .wrapping_add(moment[get_index(cube.r0, cube.g0, cube.b1)])
        .wrapping_sub(moment[get_index(cube.r0, cube.g0, cube.b0)])
}

/// (`QuantizerWu.bottom`.)
fn bottom(cube: &WuBox, direction: Direction, moment: &[i32]) -> i32 {
    match direction {
        Direction::Red => 0i32
            .wrapping_sub(moment[get_index(cube.r0, cube.g1, cube.b1)])
            .wrapping_add(moment[get_index(cube.r0, cube.g1, cube.b0)])
            .wrapping_add(moment[get_index(cube.r0, cube.g0, cube.b1)])
            .wrapping_sub(moment[get_index(cube.r0, cube.g0, cube.b0)]),
        Direction::Green => 0i32
            .wrapping_sub(moment[get_index(cube.r1, cube.g0, cube.b1)])
            .wrapping_add(moment[get_index(cube.r1, cube.g0, cube.b0)])
            .wrapping_add(moment[get_index(cube.r0, cube.g0, cube.b1)])
            .wrapping_sub(moment[get_index(cube.r0, cube.g0, cube.b0)]),
        Direction::Blue => 0i32
            .wrapping_sub(moment[get_index(cube.r1, cube.g1, cube.b0)])
            .wrapping_add(moment[get_index(cube.r1, cube.g0, cube.b0)])
            .wrapping_add(moment[get_index(cube.r0, cube.g1, cube.b0)])
            .wrapping_sub(moment[get_index(cube.r0, cube.g0, cube.b0)]),
    }
}

/// (`QuantizerWu.top`.)
fn top(cube: &WuBox, direction: Direction, position: i32, moment: &[i32]) -> i32 {
    match direction {
        Direction::Red => moment[get_index(position, cube.g1, cube.b1)]
            .wrapping_sub(moment[get_index(position, cube.g1, cube.b0)])
            .wrapping_sub(moment[get_index(position, cube.g0, cube.b1)])
            .wrapping_add(moment[get_index(position, cube.g0, cube.b0)]),
        Direction::Green => moment[get_index(cube.r1, position, cube.b1)]
            .wrapping_sub(moment[get_index(cube.r1, position, cube.b0)])
            .wrapping_sub(moment[get_index(cube.r0, position, cube.b1)])
            .wrapping_add(moment[get_index(cube.r0, position, cube.b0)]),
        Direction::Blue => moment[get_index(cube.r1, cube.g1, position)]
            .wrapping_sub(moment[get_index(cube.r1, cube.g0, position)])
            .wrapping_sub(moment[get_index(cube.r0, cube.g1, position)])
            .wrapping_add(moment[get_index(cube.r0, cube.g0, position)]),
    }
}

/// Image quantizer that divides the image's pixels into clusters by
/// recursively cutting an RGB cube, based on the weight of pixels in each
/// area of the cube (Xiaolin Wu, Graphics Gems II, 1991).
///
/// Ported from `quantize/QuantizerWu.java`; private here because Java's
/// `QuantizerCelebi` is the public entry point (see the module doc).
struct QuantizerWu {
    weights: Vec<i32>,
    moments_r: Vec<i32>,
    moments_g: Vec<i32>,
    moments_b: Vec<i32>,
    moments: Vec<f64>,
    cubes: Vec<WuBox>,
}

impl QuantizerWu {
    fn new() -> QuantizerWu {
        QuantizerWu {
            weights: Vec::new(),
            moments_r: Vec::new(),
            moments_g: Vec::new(),
            moments_b: Vec::new(),
            moments: Vec::new(),
            cubes: Vec::new(),
        }
    }

    /// (`QuantizerWu.quantize`: map → histogram → moments → boxes →
    /// result colors.) Returns the result colors in Java's `LinkedHashMap`
    /// key order (deduplicated, first occurrence wins).
    fn quantize(pixels: &[u32], max_colors: usize) -> Vec<u32> {
        // QuantizerMap: count pixels, insertion-ordered.
        let mut pixel_by_count = OrderedMap::new();
        for &pixel in pixels {
            let new_count = pixel_by_count.get(pixel).map_or(1, |count| count + 1);
            pixel_by_count.insert(pixel, new_count);
        }
        let mut wu = QuantizerWu::new();
        wu.construct_histogram(&pixel_by_count);
        wu.create_moments();
        let result_count = wu.create_boxes(max_colors);
        let colors = wu.create_result(result_count);
        // Java collects the colors into a LinkedHashMap keyed by color.
        let mut result = OrderedMap::new();
        for color in colors {
            result.insert(color, 0);
        }
        result.keys().collect()
    }

    /// (`QuantizerWu.constructHistogram`.)
    fn construct_histogram(&mut self, pixels: &OrderedMap) {
        self.weights = vec![0; TOTAL_SIZE];
        self.moments_r = vec![0; TOTAL_SIZE];
        self.moments_g = vec![0; TOTAL_SIZE];
        self.moments_b = vec![0; TOTAL_SIZE];
        self.moments = vec![0.0; TOTAL_SIZE];

        for &(pixel, count) in pixels.entries() {
            let red = ColorUtils::red_from_argb(pixel) as i32;
            let green = ColorUtils::green_from_argb(pixel) as i32;
            let blue = ColorUtils::blue_from_argb(pixel) as i32;
            let bits_to_remove = 8 - INDEX_BITS;
            let i_r = (red >> bits_to_remove) + 1;
            let i_g = (green >> bits_to_remove) + 1;
            let i_b = (blue >> bits_to_remove) + 1;
            let index = get_index(i_r, i_g, i_b);
            let count = count as i32;
            self.weights[index] = self.weights[index].wrapping_add(count);
            self.moments_r[index] = self.moments_r[index].wrapping_add(red.wrapping_mul(count));
            self.moments_g[index] = self.moments_g[index].wrapping_add(green.wrapping_mul(count));
            self.moments_b[index] = self.moments_b[index].wrapping_add(blue.wrapping_mul(count));
            // Java: moments[index] += count * (red² + green² + blue²), all
            // int arithmetic, then widened to double.
            let sum_of_squares = red
                .wrapping_mul(red)
                .wrapping_add(green.wrapping_mul(green))
                .wrapping_add(blue.wrapping_mul(blue));
            self.moments[index] += f64::from(count.wrapping_mul(sum_of_squares));
        }
    }

    /// (`QuantizerWu.createMoments`.)
    fn create_moments(&mut self) {
        for r in 1..INDEX_COUNT {
            let mut area = [0i32; INDEX_COUNT];
            let mut area_r = [0i32; INDEX_COUNT];
            let mut area_g = [0i32; INDEX_COUNT];
            let mut area_b = [0i32; INDEX_COUNT];
            let mut area2 = [0f64; INDEX_COUNT];

            for g in 1..INDEX_COUNT {
                let mut line = 0i32;
                let mut line_r = 0i32;
                let mut line_g = 0i32;
                let mut line_b = 0i32;
                let mut line2 = 0f64;
                for b in 1..INDEX_COUNT {
                    let index = get_index(r as i32, g as i32, b as i32);
                    line = line.wrapping_add(self.weights[index]);
                    line_r = line_r.wrapping_add(self.moments_r[index]);
                    line_g = line_g.wrapping_add(self.moments_g[index]);
                    line_b = line_b.wrapping_add(self.moments_b[index]);
                    line2 += self.moments[index];

                    area[b] = area[b].wrapping_add(line);
                    area_r[b] = area_r[b].wrapping_add(line_r);
                    area_g[b] = area_g[b].wrapping_add(line_g);
                    area_b[b] = area_b[b].wrapping_add(line_b);
                    area2[b] += line2;

                    let previous_index = get_index(r as i32 - 1, g as i32, b as i32);
                    self.weights[index] = self.weights[previous_index].wrapping_add(area[b]);
                    self.moments_r[index] = self.moments_r[previous_index].wrapping_add(area_r[b]);
                    self.moments_g[index] = self.moments_g[previous_index].wrapping_add(area_g[b]);
                    self.moments_b[index] = self.moments_b[previous_index].wrapping_add(area_b[b]);
                    self.moments[index] = self.moments[previous_index] + area2[b];
                }
            }
        }
    }

    /// (`QuantizerWu.createBoxes`.) Returns the generated color count
    /// (Java's `CreateBoxesResult.resultCount`).
    fn create_boxes(&mut self, max_color_count: usize) -> usize {
        self.cubes = vec![WuBox::default(); max_color_count];
        let mut volume_variance = vec![0f64; max_color_count];
        // Java throws ArrayIndexOutOfBoundsException here for
        // max_color_count == 0; the Rust index panic mirrors it.
        self.cubes[0].r1 = (INDEX_COUNT - 1) as i32;
        self.cubes[0].g1 = (INDEX_COUNT - 1) as i32;
        self.cubes[0].b1 = (INDEX_COUNT - 1) as i32;

        let mut generated_color_count = max_color_count;
        let mut next = 0usize;
        let mut i = 1usize;
        while i < max_color_count {
            // WuBox is Copy: work on copies and write back, mirroring
            // Java's reference semantics (cut() leaves its arguments
            // untouched when it returns false).
            let mut one = self.cubes[next];
            let mut two = self.cubes[i];
            if self.cut(&mut one, &mut two) {
                self.cubes[next] = one;
                self.cubes[i] = two;
                volume_variance[next] = if one.vol > 1 {
                    self.variance(&one)
                } else {
                    0.0
                };
                volume_variance[i] = if two.vol > 1 {
                    self.variance(&two)
                } else {
                    0.0
                };
            } else {
                volume_variance[next] = 0.0;
                i = i.wrapping_sub(1);
            }

            next = 0;
            let mut temp = volume_variance[0];
            let mut j = 1usize;
            while j <= i {
                if volume_variance[j] > temp {
                    temp = volume_variance[j];
                    next = j;
                }
                j += 1;
            }
            if temp <= 0.0 {
                generated_color_count = i + 1;
                break;
            }
            i += 1;
        }
        generated_color_count
    }

    /// (`QuantizerWu.createResult`.)
    fn create_result(&self, color_count: usize) -> Vec<u32> {
        let mut colors = Vec::new();
        for cube in self.cubes.iter().take(color_count) {
            let weight = volume(cube, &self.weights);
            if weight > 0 {
                // Java int division truncates toward zero, like Rust's.
                let r = volume(cube, &self.moments_r) / weight;
                let g = volume(cube, &self.moments_g) / weight;
                let b = volume(cube, &self.moments_b) / weight;
                let color = (0xFFu32 << 24)
                    | (((r & 0x0FF) as u32) << 16)
                    | (((g & 0x0FF) as u32) << 8)
                    | (b & 0x0FF) as u32;
                colors.push(color);
            }
        }
        colors
    }

    /// (`QuantizerWu.variance`.)
    fn variance(&self, cube: &WuBox) -> f64 {
        let dr = volume(cube, &self.moments_r);
        let dg = volume(cube, &self.moments_g);
        let db = volume(cube, &self.moments_b);
        let xx = self.moments[get_index(cube.r1, cube.g1, cube.b1)]
            - self.moments[get_index(cube.r1, cube.g1, cube.b0)]
            - self.moments[get_index(cube.r1, cube.g0, cube.b1)]
            + self.moments[get_index(cube.r1, cube.g0, cube.b0)]
            - self.moments[get_index(cube.r0, cube.g1, cube.b1)]
            + self.moments[get_index(cube.r0, cube.g1, cube.b0)]
            + self.moments[get_index(cube.r0, cube.g0, cube.b1)]
            - self.moments[get_index(cube.r0, cube.g0, cube.b0)];

        // Java: int hypotenuse = dr*dr + dg*dg + db*db (wrapping int math).
        let hypotenuse = dr
            .wrapping_mul(dr)
            .wrapping_add(dg.wrapping_mul(dg))
            .wrapping_add(db.wrapping_mul(db));
        let vol = volume(cube, &self.weights);
        xx - f64::from(hypotenuse) / f64::from(vol)
    }

    /// (`QuantizerWu.cut`.)
    fn cut(&self, one: &mut WuBox, two: &mut WuBox) -> bool {
        let whole_r = volume(one, &self.moments_r);
        let whole_g = volume(one, &self.moments_g);
        let whole_b = volume(one, &self.moments_b);
        let whole_w = volume(one, &self.weights);

        let max_r_result = self.maximize(
            one,
            Direction::Red,
            one.r0 + 1,
            one.r1,
            whole_r,
            whole_g,
            whole_b,
            whole_w,
        );
        let max_g_result = self.maximize(
            one,
            Direction::Green,
            one.g0 + 1,
            one.g1,
            whole_r,
            whole_g,
            whole_b,
            whole_w,
        );
        let max_b_result = self.maximize(
            one,
            Direction::Blue,
            one.b0 + 1,
            one.b1,
            whole_r,
            whole_g,
            whole_b,
            whole_w,
        );
        let cut_direction;
        let max_r = max_r_result.1;
        let max_g = max_g_result.1;
        let max_b = max_b_result.1;
        if max_r >= max_g && max_r >= max_b {
            if max_r_result.0 < 0 {
                return false;
            }
            cut_direction = Direction::Red;
        } else if max_g >= max_r && max_g >= max_b {
            cut_direction = Direction::Green;
        } else {
            cut_direction = Direction::Blue;
        }

        two.r1 = one.r1;
        two.g1 = one.g1;
        two.b1 = one.b1;

        match cut_direction {
            Direction::Red => {
                one.r1 = max_r_result.0;
                two.r0 = one.r1;
                two.g0 = one.g0;
                two.b0 = one.b0;
            }
            Direction::Green => {
                one.g1 = max_g_result.0;
                two.r0 = one.r0;
                two.g0 = one.g1;
                two.b0 = one.b0;
            }
            Direction::Blue => {
                one.b1 = max_b_result.0;
                two.r0 = one.r0;
                two.g0 = one.g0;
                two.b0 = one.b1;
            }
        }

        one.vol = (one.r1 - one.r0) * (one.g1 - one.g0) * (one.b1 - one.b0);
        two.vol = (two.r1 - two.r0) * (two.g1 - two.g0) * (two.b1 - two.b0);

        true
    }

    /// (`QuantizerWu.maximize`.) Returns `(cutLocation, maximum)`; a
    /// negative cut location means the cut is impossible.
    #[allow(clippy::too_many_arguments)]
    fn maximize(
        &self,
        cube: &WuBox,
        direction: Direction,
        first: i32,
        last: i32,
        whole_r: i32,
        whole_g: i32,
        whole_b: i32,
        whole_w: i32,
    ) -> (i32, f64) {
        let bottom_r = bottom(cube, direction, &self.moments_r);
        let bottom_g = bottom(cube, direction, &self.moments_g);
        let bottom_b = bottom(cube, direction, &self.moments_b);
        let bottom_w = bottom(cube, direction, &self.weights);

        let mut max = 0f64;
        let mut cut = -1i32;

        let mut i = first;
        while i < last {
            let mut half_r = bottom_r.wrapping_add(top(cube, direction, i, &self.moments_r));
            let mut half_g = bottom_g.wrapping_add(top(cube, direction, i, &self.moments_g));
            let mut half_b = bottom_b.wrapping_add(top(cube, direction, i, &self.moments_b));
            let mut half_w = bottom_w.wrapping_add(top(cube, direction, i, &self.weights));
            if half_w == 0 {
                i += 1;
                continue;
            }

            // Java: double tempNumerator = halfR*halfR + halfG*halfG +
            // halfB*halfB — int multiplication and addition, then widened.
            let temp_numerator = half_r
                .wrapping_mul(half_r)
                .wrapping_add(half_g.wrapping_mul(half_g))
                .wrapping_add(half_b.wrapping_mul(half_b)) as f64;
            let temp_denominator = f64::from(half_w);
            let mut temp = temp_numerator / temp_denominator;

            half_r = whole_r.wrapping_sub(half_r);
            half_g = whole_g.wrapping_sub(half_g);
            half_b = whole_b.wrapping_sub(half_b);
            half_w = whole_w.wrapping_sub(half_w);
            if half_w == 0 {
                i += 1;
                continue;
            }

            let temp_numerator = half_r
                .wrapping_mul(half_r)
                .wrapping_add(half_g.wrapping_mul(half_g))
                .wrapping_add(half_b.wrapping_mul(half_b)) as f64;
            let temp_denominator = f64::from(half_w);
            temp += temp_numerator / temp_denominator;

            if temp > max {
                max = temp;
                cut = i;
            }
            i += 1;
        }
        (cut, max)
    }
}

// Java's `QuantizerWsmeans.Distance` pairs a cluster index with a distance;
// the index is only ever read into `indexMatrix`, which the pinned revision
// computes but never reads (see the module doc). This port therefore keeps
// plain `f64` distance rows; the diagonal entries keep Java's unset
// sentinel distance of -1.0 (Distance's default).

/// (`QuantizerWsmeans.MAX_ITERATIONS`.)
const MAX_ITERATIONS: usize = 10;
/// (`QuantizerWsmeans.MIN_MOVEMENT_DISTANCE`.)
const MIN_MOVEMENT_DISTANCE: f64 = 3.0;

/// Weighted square means k-means with the triangle-inequality optimization
/// and pixel deduplication (M. Emre Celebi, 2011).
///
/// Ported from `quantize/QuantizerWsmeans.java`, including this revision's
/// quirks (see the module doc): the sorted-row skip check combined with the
/// unsorted `clusters[j]` candidate lookup, the exact `java.util.Random`
/// port, and the stable row sort.
fn quantize_wsmeans(
    input_pixels: &[u32],
    starting_clusters: &[u32],
    max_colors: usize,
) -> OrderedMap {
    // Uses a seeded random number generator to ensure consistent results.
    let mut random = JavaRandom::new(0x42688);

    let mut pixel_to_count = OrderedMap::new();
    let mut points: Vec<[f64; 3]> = Vec::with_capacity(input_pixels.len());
    let mut pixels: Vec<u32> = Vec::with_capacity(input_pixels.len());

    let mut point_count = 0usize;
    for &input_pixel in input_pixels {
        match pixel_to_count.get(input_pixel) {
            None => {
                points.push(lab_from_int(input_pixel));
                pixels.push(input_pixel);
                point_count += 1;
                pixel_to_count.insert(input_pixel, 1);
            }
            Some(pixel_count) => {
                pixel_to_count.insert(input_pixel, pixel_count + 1);
            }
        }
    }

    let mut counts = vec![0i32; point_count];
    for (i, &pixel) in pixels.iter().enumerate() {
        counts[i] = pixel_to_count.get(pixel).unwrap() as i32;
    }

    let mut cluster_count = max_colors.min(point_count);
    if !starting_clusters.is_empty() {
        cluster_count = cluster_count.min(starting_clusters.len());
    }

    let mut clusters = vec![[0f64; 3]; cluster_count];
    let mut clusters_created = 0usize;
    for (i, &starting_cluster) in starting_clusters.iter().enumerate() {
        // Java writes clusters[i] for i < startingClusters.length; an index
        // beyond cluster_count throws ArrayIndexOutOfBoundsException there
        // and panics here (unreachable via QuantizerCelebi).
        clusters[i] = lab_from_int(starting_cluster);
        clusters_created += 1;
    }

    let additional_clusters_needed = cluster_count - clusters_created;
    if additional_clusters_needed > 0 {
        // Deviation (documented in the module doc): the Java loop body is
        // empty at this revision, leaving these slots null (NPE on use).
        // The path is unreachable via QuantizerCelebi; the slots keep their
        // [0, 0, 0] initialization here.
    }

    let mut cluster_indices = vec![0usize; point_count];
    for index in cluster_indices.iter_mut() {
        *index = random.next_int(cluster_count as i32) as usize;
    }

    let mut distance_to_index_matrix = vec![vec![-1.0f64; cluster_count]; cluster_count];

    let mut pixel_count_sums = vec![0i32; cluster_count];
    for iteration in 0..MAX_ITERATIONS {
        for i in 0..cluster_count {
            for j in (i + 1)..cluster_count {
                let distance = lab_distance(clusters[i], clusters[j]);
                distance_to_index_matrix[j][i] = distance;
                distance_to_index_matrix[i][j] = distance;
            }
            // Java's Arrays.sort on the Distance row is stable and orders by
            // Double.compare(distance); Rust's sort_by is stable and
            // total_cmp matches Double.compare semantics.
            distance_to_index_matrix[i].sort_by(f64::total_cmp);
        }

        let mut points_moved = 0;
        for i in 0..point_count {
            let point = points[i];
            let previous_cluster_index = cluster_indices[i];
            let previous_cluster = clusters[previous_cluster_index];
            let previous_distance = lab_distance(point, previous_cluster);

            let mut minimum_distance = previous_distance;
            let mut new_cluster_index: i32 = -1;
            // Keep the Java loop shape: `j` is deliberately both a position
            // in the sorted distance row and an index into `clusters` (the
            // pinned-revision quirk documented in the module doc), so an
            // iterator rewrite would misrepresent the ported behavior.
            #[allow(clippy::needless_range_loop)]
            for j in 0..cluster_count {
                // Pinned-revision quirk (ported verbatim, see module doc):
                // the skip check reads the sorted row at position j, but the
                // candidate distance is computed against clusters[j].
                if distance_to_index_matrix[previous_cluster_index][j] >= 4.0 * previous_distance {
                    continue;
                }
                let distance = lab_distance(point, clusters[j]);
                if distance < minimum_distance {
                    minimum_distance = distance;
                    new_cluster_index = j as i32;
                }
            }
            if new_cluster_index != -1 {
                let distance_change = (minimum_distance.sqrt() - previous_distance.sqrt()).abs();
                if distance_change > MIN_MOVEMENT_DISTANCE {
                    points_moved += 1;
                    cluster_indices[i] = new_cluster_index as usize;
                }
            }
        }

        if points_moved == 0 && iteration != 0 {
            break;
        }

        let mut component_a_sums = vec![0f64; cluster_count];
        let mut component_b_sums = vec![0f64; cluster_count];
        let mut component_c_sums = vec![0f64; cluster_count];
        pixel_count_sums.fill(0);
        for i in 0..point_count {
            let cluster_index = cluster_indices[i];
            let point = points[i];
            let count = counts[i];
            pixel_count_sums[cluster_index] = pixel_count_sums[cluster_index].wrapping_add(count);
            component_a_sums[cluster_index] += point[0] * f64::from(count);
            component_b_sums[cluster_index] += point[1] * f64::from(count);
            component_c_sums[cluster_index] += point[2] * f64::from(count);
        }

        for i in 0..cluster_count {
            let count = pixel_count_sums[i];
            if count == 0 {
                clusters[i] = [0., 0., 0.];
                continue;
            }
            clusters[i] = [
                component_a_sums[i] / f64::from(count),
                component_b_sums[i] / f64::from(count),
                component_c_sums[i] / f64::from(count),
            ];
        }
    }

    let mut argb_to_population = OrderedMap::new();
    for i in 0..cluster_count {
        let count = pixel_count_sums[i];
        if count == 0 {
            continue;
        }

        let possible_new_cluster = int_from_lab(clusters[i]);
        if argb_to_population.contains_key(possible_new_cluster) {
            continue;
        }

        argb_to_population.insert(possible_new_cluster, count as u32);
    }

    argb_to_population
}

/// An image quantizer that improves on the quality of a standard k-means
/// algorithm by setting the k-means initial state to the output of a Wu
/// quantizer instead of random centroids, and improves on speed with the
/// weighted-square-means optimizations.
///
/// Ported from `quantize/QuantizerCelebi.java`. This algorithm was designed
/// by M. Emre Celebi and was found in their 2011 paper, "Improving the
/// Performance of K-Means for Color Quantization"
/// (<https://arxiv.org/abs/1101.0395>).
pub struct QuantizerCelebi;

impl QuantizerCelebi {
    /// Reduce the number of colors needed to represent the input,
    /// minimizing the difference between the original image and the
    /// recolored image.
    ///
    /// * `pixels`: colors in ARGB format.
    /// * `max_colors`: the number of colors to divide the image into. A
    ///   lower number of colors may be returned.
    ///
    /// Returns the quantized colors with the number of pixels in the
    /// original image that correspond to each color, in Java's
    /// `LinkedHashMap` iteration order.
    pub fn quantize(pixels: &[u32], max_colors: usize) -> QuantizerResult {
        let wu_clusters = QuantizerWu::quantize(pixels, max_colors);
        let result = quantize_wsmeans(pixels, &wu_clusters, max_colors);
        QuantizerResult {
            color_to_count: result.into_entries(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Absolute tolerance for full-precision golden values dumped from the
    /// Java reference implementation at revision bd811e4 (same rationale as
    /// in [`crate::theme::color`]: ULP-level libm differences between
    /// HotSpot's fdlibm and the system libm are orders of magnitude
    /// smaller). ARGB results are asserted with exact equality.
    const TOL: f64 = 1e-7;

    #[track_caller]
    fn assert_close(actual: f64, expected: f64, what: &str) {
        assert!(
            (actual - expected).abs() <= TOL,
            "{what}: expected {expected:.17e}, got {actual:.17e} (tol {TOL:.1e})"
        );
    }

    /// Asserts hue/chroma/tone (tolerance) and the ARGB (exact) of an HCT
    /// color against a Java reference dump.
    #[track_caller]
    fn assert_hct(hct: &Hct, hue: f64, chroma: f64, tone: f64, argb: u32, what: &str) {
        assert_close(hct.hue(), hue, &format!("{what}.hue"));
        assert_close(hct.chroma(), chroma, &format!("{what}.chroma"));
        assert_close(hct.tone(), tone, &format!("{what}.tone"));
        assert_eq!(hct.to_int(), argb, "{what}.argb");
    }

    /// Asserts hue/chroma (tolerance) and the key color of a palette
    /// against a Java reference dump.
    #[track_caller]
    fn assert_palette(
        palette: &TonalPalette,
        hue: f64,
        chroma: f64,
        key: (f64, f64, f64, u32),
        what: &str,
    ) {
        assert_close(palette.hue(), hue, &format!("{what}.hue"));
        assert_close(palette.chroma(), chroma, &format!("{what}.chroma"));
        assert_hct(
            &palette.key_color(),
            key.0,
            key.1,
            key.2,
            key.3,
            &format!("{what}.key"),
        );
    }

    // ------------------------------------------------------------------
    // TonalPalette (scenarios: MaterialKolor TonalPaletteTest.kt; expected
    // values: full-precision dumps of the pinned Java reference)
    // ------------------------------------------------------------------

    #[test]
    fn tonal_palette_from_int_golden() {
        // TonalPaletteTest.fromInt uses the Kotlin literal 0xFF0000, i.e.
        // ARGB 0x00FF0000 (alpha 0x00).
        let palette = TonalPalette::from_int(0x00FF_0000);
        assert_palette(
            &palette,
            27.408225137158738,
            113.3578873937978,
            (
                27.408225137158738,
                113.3578873937978,
                53.23288178584245,
                0x00FF_0000,
            ),
            "fromInt(00FF0000)",
        );

        let palette = TonalPalette::from_int(0xFF00_00FF);
        assert_palette(
            &palette,
            282.78817956187277,
            87.23069368032536,
            (
                282.78817956187277,
                87.23069368032536,
                32.302586667249486,
                0xFF00_00FF,
            ),
            "fromInt(FF0000FF)",
        );
    }

    #[test]
    fn tonal_palette_from_hct_golden() {
        // TonalPaletteTest.fromHct: Hct.from(0, 100, 50).
        let hct = Hct::from(0.0, 100.0, 50.0);
        let palette = TonalPalette::from_hct(&hct);
        assert_palette(
            &palette,
            359.9393363219093,
            96.4040147195674,
            (
                359.9393363219093,
                96.4040147195674,
                50.06078983408901,
                0xFFE7_007D,
            ),
            "fromHct(Hct.from(0,100,50))",
        );
        // fromHct stores the passed Hct as the key color.
        assert_eq!(palette.key_color(), hct);
    }

    #[test]
    fn tonal_palette_from_hue_and_chroma_golden() {
        // TonalPaletteTest.fromHueAndChromaBroken: hue 180 (cyan), chroma 50.
        let palette = TonalPalette::from_hue_and_chroma(180.0, 50.0);
        assert_palette(
            &palette,
            180.0,
            50.0,
            (
                179.714581020087,
                50.12332180002686,
                66.07992984967812,
                0xFF02_B59B,
            ),
            "fromHueAndChroma(180,50)",
        );
    }

    #[test]
    fn tonal_palette_tone_golden() {
        // TonalPaletteTest.tone: palette (240, 50), tones 0..100 step 10.
        let palette = TonalPalette::from_hue_and_chroma(240.0, 50.0);
        let expected = [
            (0.0, 0xFF00_0000),
            (10.0, 0xFF00_1E2E),
            (20.0, 0xFF00_344D),
            (30.0, 0xFF00_4C6D),
            (40.0, 0xFF00_6590),
            (50.0, 0xFF00_7FB4),
            (60.0, 0xFF26_99D4),
            (70.0, 0xFF4D_B4F1),
            (80.0, 0xFF88_CEFF),
            (90.0, 0xFFC8_E6FF),
            (100.0, 0xFFFF_FFFF),
        ];
        for (tone, argb) in expected {
            assert_eq!(palette.tone(tone), argb, "tone({tone})");
        }
        // The cache returns the same values on repeat calls.
        for (tone, argb) in expected {
            assert_eq!(palette.tone(tone), argb, "cached tone({tone})");
        }
    }

    #[test]
    fn tonal_palette_get_hct_golden() {
        // TonalPaletteTest.getHct: palette (300, 60), tones 0/25/50/75/100.
        let palette = TonalPalette::from_hue_and_chroma(300.0, 60.0);
        let expected = [
            (0.0, 0.0, 0.0, 0.0, 0xFF00_0000),
            (
                25.0,
                300.2192027108861,
                60.13616812554223,
                25.01501933115886,
                0xFF47_1D96,
            ),
            (
                50.0,
                300.0984580135203,
                60.08009268170703,
                49.86991941083184,
                0xFF84_61D6,
            ),
            (
                75.0,
                299.76524407343464,
                44.228881086781406,
                75.11465026800565,
                0xFFC4_ACFF,
            ),
            (
                100.0,
                209.49195947383808,
                2.8690352036773996,
                100.0,
                0xFFFF_FFFF,
            ),
        ];
        for (tone, hue, chroma, hct_tone, argb) in expected {
            assert_hct(
                &palette.hct(tone),
                hue,
                chroma,
                hct_tone,
                argb,
                &format!("getHct({tone})"),
            );
        }
    }

    #[test]
    fn tonal_palette_yellow_tone99_golden() {
        // TonalPaletteTest.getHct_yellowTone99_matchesAveragedTone:
        // yellow hues at T99 must route getHct through
        // Hct.fromInt(tone(99)). Expected values: Java reference dumps.
        let cases = [
            // hue, tone98, tone99, tone100, getHct99 (hue, chroma, tone, argb), key (h, c, t, argb)
            (
                105.0,
                0xFFFF_F9E6,
                0xFFFF_FCF3,
                0xFFFF_FFFF,
                (
                    116.70083725192842,
                    4.114824174470409,
                    98.96688332936375,
                    0xFFFF_FCF3,
                ),
                (
                    105.26196147171372,
                    50.092375122111434,
                    57.034508687343134,
                    0xFF96_8B04,
                ),
            ),
            (
                110.0,
                0xFFFF_FCC8,
                0xFFFF_FEE4,
                0xFFFF_FFFF,
                (
                    115.37739813955405,
                    11.339646056825964,
                    99.12145219989061,
                    0xFFFF_FEE4,
                ),
                (
                    110.5105593756784,
                    50.10149837333886,
                    53.10034185261836,
                    0xFF84_8300,
                ),
            ),
            (
                115.0,
                0xFFFA_FFAE,
                0xFFFD_FFD7,
                0xFFFF_FFFF,
                (
                    116.92518047481349,
                    17.197447017234996,
                    98.94998213237128,
                    0xFFFD_FFD7,
                ),
                (
                    115.35174452343134,
                    50.137840822446094,
                    50.03900956791888,
                    0xFF75_7D01,
                ),
            ),
            (
                120.0,
                0xFFF6_FFC1,
                0xFFFB_FFE0,
                0xFFFF_FFFF,
                (
                    122.2750685190186,
                    14.062772989959367,
                    98.99017312756433,
                    0xFFFB_FFE0,
                ),
                (
                    120.0845410100503,
                    50.063685354401734,
                    50.13410091129096,
                    0xFF6E_7F10,
                ),
            ),
            (
                124.0,
                0xFFF3_FFCB,
                0xFFF9_FFE5,
                0xFFFF_FFFF,
                (
                    128.2131962208269,
                    12.578425166978384,
                    98.95310714540851,
                    0xFFF9_FFE5,
                ),
                (
                    124.19247544815954,
                    50.05864207087735,
                    49.968263836153426,
                    0xFF67_8019,
                ),
            ),
        ];
        for (hue, tone98, tone99, tone100, get_hct99, key) in cases {
            let palette = TonalPalette::from_hue_and_chroma(hue, 50.0);
            let what = format!("yellow hue {hue}");
            assert_eq!(palette.tone(98.0), tone98, "{what}.tone(98)");
            assert_eq!(palette.tone(99.0), tone99, "{what}.tone(99)");
            assert_eq!(palette.tone(100.0), tone100, "{what}.tone(100)");
            assert_hct(
                &palette.hct(99.0),
                get_hct99.0,
                get_hct99.1,
                get_hct99.2,
                get_hct99.3,
                &format!("{what}.getHct(99)"),
            );
            assert_hct(
                &palette.key_color(),
                key.0,
                key.1,
                key.2,
                key.3,
                &format!("{what}.key"),
            );
            // The Kotlin regression assertion: getHct(99) ==
            // Hct.fromInt(tone(99)) exactly.
            let expected = Hct::from_int(palette.tone(99.0));
            let actual = palette.hct(99.0);
            assert_eq!(actual.hue(), expected.hue(), "{what}.getHct99 hue");
            assert_eq!(actual.chroma(), expected.chroma(), "{what}.getHct99 chroma");
            assert_eq!(actual.tone(), expected.tone(), "{what}.getHct99 tone");
            // tone(99) is the average of tones 98 and 100 for yellow hues.
            assert_eq!(
                palette.tone(99.0),
                average_argb(palette.tone(98.0), palette.tone(100.0)),
                "{what}.tone(99) is the T98/T100 average"
            );
        }
    }

    #[test]
    fn tonal_palette_non_yellow_tone99_golden() {
        // TonalPaletteTest.getHct_nonYellowTone99_unaffected. Expected
        // values: Java reference dumps.
        let cases = [
            // hue, tone99, getHct99 (hue, chroma, tone, argb)
            (
                0.0,
                0xFFFF_FBFF,
                (
                    285.02046033338536,
                    3.4659606954174484,
                    99.01508039868104,
                    0xFFFF_FBFF,
                ),
            ),
            (
                60.0,
                0xFFFF_FBFF,
                (
                    285.02046033338536,
                    3.4659606954174484,
                    99.01508039868104,
                    0xFFFF_FBFF,
                ),
            ),
            (
                104.999,
                0xFFFF_FBFF,
                (
                    285.02046033338536,
                    3.4659606954174484,
                    99.01508039868104,
                    0xFFFF_FBFF,
                ),
            ),
            (
                125.0,
                0xFFFA_FFE3,
                (
                    125.30285603688681,
                    13.115434619611415,
                    98.98190801118325,
                    0xFFFA_FFE3,
                ),
            ),
            (
                240.0,
                0xFFFB_FCFF,
                (
                    237.32512587364334,
                    4.354266444243448,
                    98.96616094235473,
                    0xFFFB_FCFF,
                ),
            ),
            (
                300.0,
                0xFFFF_FBFF,
                (
                    285.02046033338536,
                    3.4659606954174484,
                    99.01508039868104,
                    0xFFFF_FBFF,
                ),
            ),
        ];
        for (hue, tone99, get_hct99) in cases {
            let palette = TonalPalette::from_hue_and_chroma(hue, 50.0);
            let what = format!("non-yellow hue {hue}");
            assert_eq!(palette.tone(99.0), tone99, "{what}.tone(99)");
            assert_hct(
                &palette.hct(99.0),
                get_hct99.0,
                get_hct99.1,
                get_hct99.2,
                get_hct99.3,
                &format!("{what}.getHct(99)"),
            );
            // The Kotlin assertion: for non-yellow hues getHct(99) equals a
            // direct Hct.from(hue, chroma, 99) exactly.
            let direct = Hct::from(hue, palette.chroma(), 99.0);
            let via_palette = palette.hct(99.0);
            assert_eq!(via_palette.hue(), direct.hue(), "{what}.getHct99 hue");
            assert_eq!(
                via_palette.chroma(),
                direct.chroma(),
                "{what}.getHct99 chroma"
            );
            assert_eq!(via_palette.tone(), direct.tone(), "{what}.getHct99 tone");
        }
    }

    #[test]
    fn tonal_palette_clone_matches_original() {
        // The scheme slice requires TonalPalette: Clone
        // (DynamicScheme::with_mode); a clone must behave identically.
        let palette = TonalPalette::from_hue_and_chroma(240.0, 50.0);
        let _ = palette.tone(50.0); // populate the cache before cloning
        let clone = palette.clone();
        assert_eq!(clone.hue(), palette.hue());
        assert_eq!(clone.chroma(), palette.chroma());
        assert_eq!(clone.key_color(), palette.key_color());
        for tone in [0.0, 10.0, 50.0, 90.0, 99.0, 100.0] {
            assert_eq!(clone.tone(tone), palette.tone(tone), "clone tone({tone})");
        }
        // A yellow clone keeps the T99 averaging behavior.
        let yellow = TonalPalette::from_hue_and_chroma(110.0, 50.0);
        let yellow_clone = yellow.clone();
        assert_eq!(yellow_clone.tone(99.0), yellow.tone(99.0));
        assert_eq!(yellow_clone.hct(99.0), yellow.hct(99.0));
    }

    // ------------------------------------------------------------------
    // CorePalette (scenarios + partial literals: MaterialKolor
    // CorePaletteTest.kt; remaining expected values: Java reference dumps)
    // ------------------------------------------------------------------

    #[test]
    fn core_palette_of_golden() {
        // CorePaletteTest: BLUE = 0xff0000ff; source hue/chroma literals
        // from the Kotlin test (282.78817956187277 / 87.23069368032539,
        // tolerance 1e-9 there); the Java dump of this JVM gives
        // ...536 for the chroma, within the same slack.
        const BLUE: u32 = 0xFF00_00FF;
        let source = Hct::from_int(BLUE);
        assert_close(source.hue(), 282.78817956187277, "source hue");
        assert_close(source.chroma(), 87.23069368032539, "source chroma");
        let hue = source.hue();
        let chroma = source.chroma();

        let core = CorePalette::of(BLUE);
        let palettes = [
            &core.primary,
            &core.secondary,
            &core.tertiary,
            &core.neutral,
            &core.neutral_variant,
            &core.error,
        ];
        // CorePaletteTest legacy hues/chromas assertions.
        let expected_hues = [hue, hue, hue + 60.0, hue, hue, 25.0];
        let expected_chromas = [chroma, 16.0, 24.0, 4.0, 8.0, 84.0];
        for (i, palette) in palettes.iter().enumerate() {
            assert_close(
                palette.hue(),
                expected_hues[i],
                &format!("of palette {i} hue"),
            );
            assert_close(
                palette.chroma(),
                expected_chromas[i],
                &format!("of palette {i} chroma"),
            );
        }
        // Full Java reference dumps per palette (key color + tone 50).
        let expected = [
            (
                "primary",
                (
                    282.7820732416533,
                    86.87440646021318,
                    32.994135828546085,
                    0xFF08_0CFF,
                ),
                0xFF5A_64FF,
            ),
            (
                "secondary",
                (
                    283.50001625691255,
                    16.04049718381324,
                    49.94012279224776,
                    0xFF75_758B,
                ),
                0xFF75_758B,
            ),
            (
                "tertiary",
                (
                    342.62286959129364,
                    24.26302707781689,
                    49.95903559600315,
                    0xFF93_6B84,
                ),
                0xFF93_6B84,
            ),
            (
                "neutral",
                (
                    286.64161698694824,
                    3.782887803166888,
                    49.923976154071596,
                    0xFF78_767A,
                ),
                0xFF78_767A,
            ),
            (
                "neutral_variant",
                (
                    282.8607057417118,
                    8.210691389435901,
                    50.02228802459179,
                    0xFF77_7680,
                ),
                0xFF77_7680,
            ),
            (
                "error",
                (
                    25.01013502609243,
                    84.04509263062815,
                    50.06767986742766,
                    0xFFDE_3730,
                ),
                0xFFDE_3730,
            ),
        ];
        for (i, (name, key, tone50)) in expected.iter().enumerate() {
            assert_hct(
                &palettes[i].key_color(),
                key.0,
                key.1,
                key.2,
                key.3,
                &format!("of.{name}.key"),
            );
            assert_eq!(palettes[i].tone(50.0), *tone50, "of.{name}.tone(50)");
        }

        // from_hct derives the same palettes as of (API-contract method).
        let from_hct = CorePalette::from_hct(&source);
        assert_close(
            from_hct.primary.hue(),
            core.primary.hue(),
            "from_hct primary hue",
        );
        assert_close(
            from_hct.primary.chroma(),
            core.primary.chroma(),
            "from_hct primary chroma",
        );
        assert_eq!(
            from_hct.primary.key_color(),
            core.primary.key_color(),
            "from_hct primary key"
        );
        assert_eq!(
            from_hct.error.tone(50.0),
            core.error.tone(50.0),
            "from_hct error"
        );
    }

    #[test]
    fn core_palette_content_of_golden() {
        // CorePaletteTest contentOf chromas: [chroma, chroma/3, chroma/2,
        // min(chroma/12, 4), min(chroma/6, 8), 84].
        const BLUE: u32 = 0xFF00_00FF;
        let source = Hct::from_int(BLUE);
        let hue = source.hue();
        let chroma = source.chroma();

        let core = CorePalette::content_of(BLUE);
        let palettes = [
            &core.primary,
            &core.secondary,
            &core.tertiary,
            &core.neutral,
            &core.neutral_variant,
            &core.error,
        ];
        let expected_hues = [hue, hue, hue + 60.0, hue, hue, 25.0];
        let expected_chromas = [chroma, chroma / 3.0, chroma / 2.0, 4.0, 8.0, 84.0];
        for (i, palette) in palettes.iter().enumerate() {
            assert_close(
                palette.hue(),
                expected_hues[i],
                &format!("content palette {i} hue"),
            );
            assert_close(
                palette.chroma(),
                expected_chromas[i],
                &format!("content palette {i} chroma"),
            );
        }
        // Full Java reference dumps of the content key colors.
        let expected_keys = [
            (
                282.7820732416533,
                86.87440646021318,
                32.994135828546085,
                0xFF08_0CFF,
            ),
            (
                283.47849966237396,
                29.163368655763364,
                49.8702575172653,
                0xFF71_73A0,
            ),
            (
                342.66787196597613,
                43.74203866300776,
                49.94730716997725,
                0xFFA8_5E91,
            ),
            (
                286.64161698694824,
                3.782887803166888,
                49.923976154071596,
                0xFF78_767A,
            ),
            (
                282.8607057417118,
                8.210691389435901,
                50.02228802459179,
                0xFF77_7680,
            ),
            (
                25.01013502609243,
                84.04509263062815,
                50.06767986742766,
                0xFFDE_3730,
            ),
        ];
        for (i, key) in expected_keys.iter().enumerate() {
            assert_hct(
                &palettes[i].key_color(),
                key.0,
                key.1,
                key.2,
                key.3,
                &format!("content palette {i} key"),
            );
        }
    }

    // ------------------------------------------------------------------
    // Score (scenarios: MaterialKolor ScoreTest.kt; expected values: Java
    // reference dumps — the Kotlin test compares two implementations and
    // contains no literals)
    // ------------------------------------------------------------------

    /// `(input, expected output)` pair of the Score golden tests.
    type ScoreCase = (&'static [(u32, u32)], &'static [u32]);
    /// `(input, desired, fallback, expected output)` of the Score scenario
    /// tests.
    type ScoreScenario = (&'static [(u32, u32)], usize, u32, &'static [u32]);

    #[test]
    fn score_test_cases_golden() {
        // ScoreTest.testScoreComparison, desired = 4 (Java defaults:
        // fallback 0xff4285f4, filter = true).
        let cases: [ScoreCase; 5] = [
            (
                &[(0xFF00_0000, 1), (0xFFFF_FFFF, 1), (0xFF00_00FF, 1)],
                &[0xFF00_00FF],
            ),
            (
                &[(0xFFFF_0000, 1), (0xFF00_FF00, 1), (0xFF00_00FF, 1)],
                &[0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF],
            ),
            (&[(0xFF00_0000, 1)], &[0xFF42_85F4]),
            (&[(0xFF00_8772, 1), (0xFF31_8477, 1)], &[0xFF00_8772]),
            (
                &[(0xFF00_8772, 1), (0xFF00_8587, 1), (0xFF00_7EBC, 1)],
                &[0xFF00_7EBC, 0xFF00_8772, 0xFF00_8587],
            ),
        ];
        for (i, (input, expected)) in cases.iter().enumerate() {
            assert_eq!(
                Score::score_with(input, 4, 0xFF42_85F4, true),
                expected.to_vec(),
                "score case {i}"
            );
            // The u32 API returns the best (first) color.
            assert_eq!(Score::score(input), expected[0], "score case {i} best");
        }
    }

    #[test]
    fn score_generated_scenarios_golden() {
        // ScoreTest.testGeneratedScenarios: (map, desired, fallback),
        // filter = true.
        let scenarios: [ScoreScenario; 5] = [
            (
                &[(0xFF7E_A16D, 67), (0xFFD8_CCAE, 67), (0xFF83_5C0D, 49)],
                3,
                0xFF8D_3819,
                &[0xFF7E_A16D, 0xFFD8_CCAE, 0xFF83_5C0D],
            ),
            (
                &[
                    (0xFFD3_3881, 14),
                    (0xFF32_05CC, 77),
                    (0xFF0B_48CF, 36),
                    (0xFFA0_8F5D, 81),
                ],
                4,
                0xFF7D_772B,
                &[0xFF32_05CC, 0xFFA0_8F5D, 0xFFD3_3881],
            ),
            (
                &[
                    (0xFFBE_94A6, 23),
                    (0xFFC3_3FD7, 42),
                    (0xFF89_9F36, 90),
                    (0xFF94_C574, 82),
                ],
                3,
                0xFFAA_79A4,
                &[0xFF94_C574, 0xFFC3_3FD7, 0xFFBE_94A6],
            ),
            (
                &[
                    (0xFFDF_241C, 85),
                    (0xFF68_5859, 44),
                    (0xFFD0_6D5F, 34),
                    (0xFF56_1C54, 27),
                    (0xFF71_3090, 88),
                ],
                5,
                0xFF58_C19C,
                &[0xFFDF_241C, 0xFF56_1C54],
            ),
            (
                &[
                    (0xFFBE_66F8, 41),
                    (0xFF4B_BDA9, 88),
                    (0xFF80_F6F9, 44),
                    (0xFFAB_8017, 43),
                    (0xFFE8_9307, 65),
                ],
                3,
                0xFF91_6691,
                &[0xFFAB_8017, 0xFF4B_BDA9, 0xFFBE_66F8],
            ),
        ];
        for (i, (input, desired, fallback, expected)) in scenarios.iter().enumerate() {
            assert_eq!(
                Score::score_with(input, *desired, *fallback, true),
                expected.to_vec(),
                "score scenario {i}"
            );
        }
    }

    // ------------------------------------------------------------------
    // QuantizerCelebi (scenarios: MaterialKolor QuantizerCelebiTest.kt and
    // the conformance golden data; expected values: literals from the
    // Kotlin tests where present, otherwise Java reference dumps that were
    // cross-checked against the conformance golden data)
    // ------------------------------------------------------------------

    #[test]
    fn quantizer_celebi_single_and_multiple_colors_golden() {
        // QuantizerCelebiTest.testSingleColor / testMultipleColors /
        // testRandomColor / testWhiteColor (literal expectations from the
        // Kotlin test) plus the exact entry order from the Java dump.
        let red = 0xFFFF_0000;
        let green = 0xFF00_FF00;
        let blue = 0xFF00_00FF;
        let white = 0xFFFF_FFFF;
        let random = 0xFF42_6088;

        let result = QuantizerCelebi::quantize(&[red], 256);
        assert_eq!(result.color_to_count(), &[(red, 1)]);

        let result = QuantizerCelebi::quantize(&[red, green, blue], 256);
        assert_eq!(result.len(), 3);
        // Set equality (Kotlin assertion) …
        let keys: std::collections::HashSet<u32> = result.keys().collect();
        assert_eq!(keys, [red, green, blue].into_iter().collect());
        // … and the exact insertion order (Java reference dump).
        assert_eq!(result.color_to_count(), &[(blue, 1), (red, 1), (green, 1)]);

        let result = QuantizerCelebi::quantize(&[random], 256);
        assert_eq!(result.color_to_count(), &[(random, 1)]);

        let result = QuantizerCelebi::quantize(&[white], 256);
        assert_eq!(result.color_to_count(), &[(white, 1)]);
    }

    #[test]
    fn quantizer_celebi_stability_golden() {
        // QuantizerCelebiTest.testStabilityMatchesUpstream: 84-pixel image,
        // count = 16. Expected entries: Java reference dump (the Kotlin
        // test compares two implementations).
        let image_pixels: &[u32] = &[
            0xFF050505, 0xFF000000, 0xFF000000, 0xFF000000, 0xFF000000, 0xFF090909, 0xFF060404,
            0xFF030102, 0xFF080607, 0xFF070506, 0xFF010001, 0xFF070506, 0xFF364341, 0xFF223529,
            0xFF14251C, 0xFF11221A, 0xFF1F3020, 0xFF34443A, 0xFF64817E, 0xFF638777, 0xFF486D58,
            0xFF2F5536, 0xFF467258, 0xFF7FB7B9, 0xFF6D8473, 0xFF859488, 0xFF7A947E, 0xFF5F815D,
            0xFF3A5D46, 0xFF497469, 0xFF737A73, 0xFF656453, 0xFF445938, 0xFF657C4B, 0xFF65715B,
            0xFF6A816E, 0xFF667366, 0xFF5B5547, 0xFF3B391E, 0xFF705E3D, 0xFF7F6C5E, 0xFF6D7C6C,
            0xFFA99C9C, 0xFF8B7671, 0xFF6A3229, 0xFF80514B, 0xFF857970, 0xFF4F5A4C, 0xFF897273,
            0xFF745451, 0xFF512823, 0xFF78585A, 0xFF535552, 0xFF40493F, 0xFF151616, 0xFF0A0C0C,
            0xFF050808, 0xFF010303, 0xFF000100, 0xFF010200, 0xFF191816, 0xFF181818, 0xFF0C0C0C,
            0xFF040404, 0xFF0C0C0C, 0xFF151514, 0xFFB1C3B9, 0xFFBFBFBF, 0xFFBABABA, 0xFFB7B7B7,
            0xFFB3B3B3, 0xFFADADAD, 0xFF535756, 0xFF575656, 0xFF555555, 0xFF555555, 0xFF545454,
            0xFF474646, 0xFF000000, 0xFF000000, 0xFF0B0B0B, 0xFF0B0B0B, 0xFF000000, 0xFF000000,
        ];
        let result = QuantizerCelebi::quantize(image_pixels, 16);
        let expected: &[(u32, u32)] = &[
            (0xFF04_0404, 26),
            (0xFF3E_4A41, 4),
            (0xFF7F_B7B9, 1),
            (0xFF41_654D, 6),
            (0xFF2A_3522, 3),
            (0xFF56_5551, 9),
            (0xFF86_736C, 4),
            (0xFFAB_A4A4, 2),
            (0xFF16_1B18, 6),
            (0xFF77_574D, 4),
            (0xFF67_8478, 3),
            (0xFF5D_2D26, 2),
            (0xFF6C_7E6B, 5),
            (0xFF62_7E54, 2),
            (0xFFB7_BBB9, 5),
            (0xFF7C_877D, 2),
        ];
        assert_eq!(result.color_to_count(), expected);
        assert_eq!(
            result.color_to_count().iter().map(|&(_, c)| c).sum::<u32>(),
            84,
            "total population"
        );
    }

    #[test]
    fn quantizer_celebi_conformance_golden_data() {
        // MaterialKolor conformance UpstreamQuantizerGoldenTest: the 96
        // seeded pixels must quantize (maxColors = 8) to
        // quantizerGoldenEntries, and Score.score over that result must
        // reproduce quantizerGoldenScores. The Java reference dump
        // reproduces both lists bit-for-bit.
        let pixels: &[u32] = &[
            0xFF4E5210, 0xFFEC7D68, 0xFFD19B62, 0xFF32582F, 0xFF0BB161, 0xFF2AD962, 0xFFB4AF65,
            0xFF42215F, 0xFF027C92, 0xFF5C6C58, 0xFFACF4A6, 0xFF23B8AB, 0xFF044338, 0xFFC6DABB,
            0xFF1C4E55, 0xFF657DE3, 0xFFFE059E, 0xFF744BA0, 0xFF543884, 0xFFECAB13, 0xFF811675,
            0xFFCF5F67, 0xFFC69462, 0xFFE57441, 0xFF29064F, 0xFF6F20D0, 0xFF79BCAC, 0xFF015689,
            0xFF639AE9, 0xFF65FD6B, 0xFFE13749, 0xFF14C816, 0xFF197F6D, 0xFF903C80, 0xFF54167B,
            0xFF488EC1, 0xFFD77A20, 0xFF8C39D4, 0xFF286D30, 0xFFEB1B59, 0xFFE3C73C, 0xFF9B1BF4,
            0xFF555F49, 0xFF47A3D5, 0xFF98FFD9, 0xFFEA13E1, 0xFFCC8FE7, 0xFF1396F7, 0xFF1AEF25,
            0xFF1CAE4B, 0xFF3D3D18, 0xFF13A826, 0xFF212758, 0xFF2E9CB8, 0xFFF87976, 0xFFA85A7D,
            0xFFFA4B21, 0xFF58DF3F, 0xFF5BE987, 0xFF5ADE56, 0xFFD91778, 0xFFE99DB4, 0xFFB873FA,
            0xFF2684D9, 0xFFEC8503, 0xFF698976, 0xFFA9B115, 0xFFBD4149, 0xFF26179B, 0xFFDB8F37,
            0xFF62D6D6, 0xFF0EE821, 0xFF07E583, 0xFFDE3264, 0xFF8BA4BD, 0xFFD75839, 0xFF764763,
            0xFF5F6218, 0xFFECAB2F, 0xFF57BA76, 0xFFA2BD27, 0xFFF631B9, 0xFFBB77DC, 0xFFD6C8DD,
            0xFF75A33E, 0xFFBFDD9B, 0xFFC5F1BB, 0xFF4BD5EB, 0xFFD616F1, 0xFF612662, 0xFFCDC462,
            0xFF2C599C, 0xFF3A1FBB, 0xFF0093F3, 0xFFF263E1, 0xFFB45983,
        ];
        let result = QuantizerCelebi::quantize(pixels, 8);
        // quantizerGoldenEntries (UpstreamQuantizerGoldenData.kt).
        let expected_entries: &[(u32, u32)] = &[
            (0xFF48_6048, 13),
            (0xFFDB_5765, 13),
            (0xFF56_D156, 16),
            (0xFFBC_45CB, 13),
            (0xFF44_90CC, 11),
            (0xFFA3_D3B5, 9),
            (0xFFDA_9E3C, 11),
            (0xFF52_2E85, 10),
        ];
        assert_eq!(result.color_to_count(), expected_entries);
        assert_eq!(
            result.color_to_count().iter().map(|&(_, c)| c).sum::<u32>(),
            96,
            "total population"
        );

        // quantizerGoldenScores: Score.score(colors) with the Java defaults
        // (desired 4, fallback 0xff4285f4, filter true).
        let expected_scores = [0xFF56_D156, 0xFFBC_45CB, 0xFF44_90CC, 0xFFDA_9E3C];
        assert_eq!(
            Score::score_with(result.color_to_count(), 4, 0xFF42_85F4, true),
            expected_scores.to_vec(),
            "ordered score output"
        );
        assert_eq!(Score::score(result.color_to_count()), expected_scores[0]);
    }

    // ------------------------------------------------------------------
    // JavaRandom (expected sequences dumped from java.util.Random(0x42688)
    // of the pinned reference JVM)
    // ------------------------------------------------------------------

    #[test]
    fn java_random_matches_reference() {
        let mut r = JavaRandom::new(0x42688);
        let expected: [i32; 8] = [99, 223, 68, 169, 26, 60, 183, 211];
        for e in expected {
            assert_eq!(r.next_int(256), e, "nextInt(256)");
        }

        let mut r = JavaRandom::new(0x42688);
        let expected: [i32; 8] = [5, 1, 1, 2, 0, 1, 3, 4];
        for e in expected {
            assert_eq!(r.next_int(7), e, "nextInt(7)");
        }

        let mut r = JavaRandom::new(0x42688);
        let expected: [i32; 8] = [1, 1, 2, 2, 1, 0, 0, 1];
        for e in expected {
            assert_eq!(r.next_int(3), e, "nextInt(3)");
        }

        let mut r = JavaRandom::new(0x42688);
        let expected: [i32; 8] = [6, 13, 4, 10, 1, 3, 11, 13];
        for e in expected {
            assert_eq!(r.next_int(16), e, "nextInt(16)");
        }

        let mut r = JavaRandom::new(0x42688);
        for _ in 0..3 {
            assert_eq!(r.next_int(1), 0, "nextInt(1)");
        }
    }
}
