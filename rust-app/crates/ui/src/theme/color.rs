//! HCT / CAM16 color core, ported from Google's `material-color-utilities`
//! (Java) at revision **bd811e4ca2ab94c4ce3cadc89c19b1820b9704b3** — the
//! revision pinned by MaterialKolor 6.1.0, which Metrolist uses for Dynamic
//! Color (SPEC_2025). This is slice 1 of the theme port: the color-science
//! foundation that TonalPalette / Score / DynamicScheme build on.
//!
//! Sources (all at that revision, under `/tmp/mcu-upstream-java/java/`):
//!
//! - `hct/Cam16.java`, `hct/ViewingConditions.java`, `hct/Hct.java`,
//!   `hct/HctSolver.java` — ported 1:1, including rounding/clamping behavior.
//! - `utils/ColorUtils.java`, `utils/MathUtils.java` — ported as the
//!   [`ColorUtils`] / [`MathUtils`] namespaces.
//! - `contrast/Contrast.java` — ported as [`Contrast`]; at this revision
//!   `contrastRatio` is *not* part of `ColorUtils` but lives in
//!   `contrast/Contrast.java`.
//!
//! The golden vectors in the tests come from the upstream test suites at the
//! same revision (`typescript/hct/hct_test.ts`,
//! `typescript/hct/hct_round_trip_test.ts`, `typescript/utils/utils_test.ts`,
//! `typescript/contrast/contrast_test.ts`,
//! `swift/Tests/MaterialColorUtilitiesTests/HctTests/*.swift`,
//! `swift/Tests/MaterialColorUtilitiesTests/UtilsTests/*.swift`) and from
//! full-precision dumps of the Java reference implementation itself — the same
//! reference the MaterialKolor cross-implementation tests under
//! `tools/mcu-upstream/src/test/java/hct/` (`Cam16Test.kt`, `HctTest.kt`,
//! `HctSolverTest.kt`, `ViewingConditionsTest.kt`) compare against. Those
//! Kotlin tests contain no literal expected values (they compare two
//! implementations), so their scenarios were ported as golden-value tests
//! using values dumped from the pinned Java revision for exactly those inputs.
//! No expected value was ever computed with the code under test.
//!
//! # Ported API
//!
//! - [`Cam16`]: `from_int`, `from_int_in_viewing_conditions`,
//!   `from_xyz_in_viewing_conditions`, `from_jch`, `from_ucs`,
//!   `from_ucs_in_viewing_conditions`, `distance`, `to_int`, `viewed`,
//!   `xyz_in_viewing_conditions`, plus the CAM16 / CAM16-UCS dimension
//!   accessors.
//! - [`ViewingConditions`]: `make`, `default_with_background_lstar`,
//!   `Default` (Java's `ViewingConditions.DEFAULT`, sRGB-like: D65 white
//!   point, adapting luminance 200 lux, background L* 50, surround 2.0, no
//!   discounting illuminant).
//! - [`Hct`]: `from`, `from_int`, `to_int`, `hue`/`chroma`/`tone` accessors,
//!   `set_hue`/`set_chroma`/`set_tone`, `in_viewing_conditions`,
//!   `is_blue`/`is_yellow`/`is_cyan`.
//! - [`HctSolver`]: `solve_to_int`, `solve_to_cam` (the bisection/Newton search
//!   logic, ported exactly).
//! - [`ColorUtils`]: ARGB helpers, `linearized`/`delinearized` (sRGB EOTF),
//!   `argb_from_xyz`/`xyz_from_argb`, `argb_from_lab`/`lab_from_argb`,
//!   `argb_from_lstar`/`lstar_from_argb`, `y_from_lstar`/`lstar_from_y`,
//!   `white_point_d65`, `luminance`.
//! - [`Contrast`]: `ratio_of_ys`, `ratio_of_tones`, `lighter`,
//!   `lighter_unsafe`, `darker`, `darker_unsafe` and the ratio constants.
//! - [`MathUtils`]: `signum`, `lerp`, `clamp_int`, `clamp_double`,
//!   `sanitize_degrees_int`, `sanitize_degrees_double`, `rotation_direction`,
//!   `difference_degrees`, `matrix_multiply`.
//!
//! # Documented deviations from the Java original
//!
//! - ARGB colors are `u32` (`0xAARRGGBB`) instead of Java's signed `int`;
//!   bit patterns are identical. Channel extractors return `u32`;
//!   [`ColorUtils::argb_from_rgb`] keeps Java's `int` parameters (and its
//!   `& 0xFF` masking of out-of-range inputs).
//! - Java `Math` semantics that Rust's std lib differs on are replicated
//!   exactly (see the private helpers at the bottom of the module doc):
//!   `Math.signum` returns its argument for ±0.0 (Rust's `f64::signum`
//!   returns ±1.0); `Math.max` propagates NaN and treats +0.0 as greater
//!   than -0.0 (Rust's `f64::max` ignores NaN); `Math.round` rounds half
//!   toward +infinity and returns a `long` whose Java `(int)` narrowing
//!   *wraps* (Rust's `f64::round` rounds half away from zero, and `as i32`
//!   saturates) — this matters for infinite inputs, e.g.
//!   `HctSolver::solve_to_int(90.0, 50.0, f64::INFINITY)` returns
//!   `0xFF000000` in Java because `(int) Long.MAX_VALUE == -1` clamps to 0;
//!   `Math.toRadians`/`Math.toDegrees` use the operation order
//!   `deg / 180.0 * PI` resp. `rad * 180.0 / PI` (Rust's `to_radians`/
//!   `to_degrees` multiply by a precomputed constant, which can differ by
//!   1 ulp).
//! - `ViewingConditions.DEFAULT` is exposed as `impl Default for
//!   ViewingConditions` (lazily initialized, the type is `Copy`) instead of
//!   a static final field.
//! - Java pre-allocates reusable `double[]` output arrays; this port returns
//!   `[f64; 3]` by value. `Cam16::viewed` and
//!   `Cam16::xyz_in_viewing_conditions` are package-private in Java and
//!   public here because later slices (DynamicScheme) need them from other
//!   modules. `ColorUtils::white_point_d65` returns a copy instead of the
//!   shared mutable array.
//! - Additions not present at the pinned revision: [`ColorUtils::luminance`]
//!   (relative luminance Y of an ARGB color, needed by the legibility /
//!   contrast slices).
//! - Not ported (out of slice scope): `Hct.toString`, TonalPalette, Score,
//!   Quantizer, DynamicScheme/ColorSpec. Java's `(int)` narrowing of
//!   `Math.round` results wraps for |value| ≥ 2³¹; Rust's integer `as`
//!   casts truncate identically, but the intermediate `f64 as i64` saturates
//!   like Java's `double`→`long` cast — together this reproduces Java
//!   exactly for all inputs, including NaN and ±infinity.

// Golden-value literals in the tests are verbatim full-precision dumps of
// the Java reference implementation (revision bd811e4); clippy's
// excessive_precision suggestions would truncate them, and the constants
// must stay bit-identical to the upstream sources.
#![allow(clippy::excessive_precision)]

use std::sync::LazyLock;

const PI: f64 = std::f64::consts::PI;

/// Transforms XYZ color space coordinates to 'cone'/'RGB' responses in CAM16.
/// (`Cam16.XYZ_TO_CAM16RGB`; derived scientific constants, kept bit-identical
/// across implementations on purpose.)
const XYZ_TO_CAM16RGB: [[f64; 3]; 3] = [
    [0.401288, 0.650173, -0.051461],
    [-0.250268, 1.204414, 0.045854],
    [-0.002079, 0.048952, 0.953127],
];

/// Transforms 'cone'/'RGB' responses in CAM16 to XYZ color space coordinates.
/// (`Cam16.CAM16RGB_TO_XYZ`.)
const CAM16RGB_TO_XYZ: [[f64; 3]; 3] = [
    [1.8620678, -1.0112547, 0.14918678],
    [0.38752654, 0.62144744, -0.00897398],
    [-0.01584150, -0.03412294, 1.0499644],
];

/// (`ColorUtils.SRGB_TO_XYZ`.)
const SRGB_TO_XYZ: [[f64; 3]; 3] = [
    [0.41233895, 0.35762064, 0.18051042],
    [0.2126, 0.7152, 0.0722],
    [0.01932141, 0.11916382, 0.95034478],
];

/// (`ColorUtils.XYZ_TO_SRGB`.)
const XYZ_TO_SRGB: [[f64; 3]; 3] = [
    [
        3.2413774792388685,
        -1.5376652402851851,
        -0.49885366846268053,
    ],
    [-0.9691452513005321, 1.8758853451067872, 0.04156585616912061],
    [
        0.05562093689691305,
        -0.20395524564742123,
        1.0571799111220335,
    ],
];

/// Standard white point; white on a sunny day. (`ColorUtils.WHITE_POINT_D65`.)
const WHITE_POINT_D65: [f64; 3] = [95.047, 100.0, 108.883];

/// Java `Math.signum(double)`: 1.0 / -1.0 for positive / negative input, but
/// returns the argument itself for ±0.0 (preserving the sign of zero) and NaN
/// for NaN. Rust's `f64::signum` returns ±1.0 for ±0.0 instead.
fn math_signum(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}

/// Java `Math.max(double, double)`: propagates NaN (Rust's `f64::max` returns
/// the non-NaN operand) and considers +0.0 greater than -0.0.
fn java_max(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if b.is_nan() {
        return b;
    }
    if a == b {
        // Equal values: +0.0 wins over -0.0.
        return if a.is_sign_positive() { a } else { b };
    }
    if a > b {
        a
    } else {
        b
    }
}

/// Java `Math.round(double)`: `floor(x + 0.5)` as a `long`. The `f64 as i64`
/// cast has exactly Java's `double`→`long` conversion semantics (NaN → 0,
/// saturation to `i64::MIN`/`MAX`), so this matches `Math.round` for all
/// inputs including NaN and ±infinity. Java code that then narrows the result
/// with `(int)` wraps to the low 32 bits — use `java_round_long(x) as i32`
/// for that (Rust's `i64 as i32` truncates the same way).
fn java_round_long(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

/// Java `Math.toRadians`: `angdeg / 180.0 * PI`. The operation order matters
/// for bit-exactness; Rust's `f64::to_radians` multiplies by a precomputed
/// `PI / 180` constant instead.
fn to_radians(deg: f64) -> f64 {
    deg / 180.0 * PI
}

/// Java `Math.toDegrees`: `angrad * 180.0 / PI` (see [`to_radians`]).
fn to_degrees(rad: f64) -> f64 {
    rad * 180.0 / PI
}

/// `ColorUtils.labF`.
fn lab_f(t: f64) -> f64 {
    let e = 216.0 / 24389.0;
    let kappa = 24389.0 / 27.0;
    if t > e {
        t.powf(1.0 / 3.0)
    } else {
        (kappa * t + 16.0) / 116.0
    }
}

/// `ColorUtils.labInvf`.
fn lab_invf(ft: f64) -> f64 {
    let e = 216.0 / 24389.0;
    let kappa = 24389.0 / 27.0;
    let ft3 = ft * ft * ft;
    if ft3 > e {
        ft3
    } else {
        (116.0 * ft - 16.0) / kappa
    }
}

/// sRGB-like default viewing conditions (`ViewingConditions.DEFAULT` in Java:
/// [`ViewingConditions::default_with_background_lstar`] with L* 50).
static DEFAULT_VIEWING_CONDITIONS: LazyLock<ViewingConditions> =
    LazyLock::new(|| ViewingConditions::default_with_background_lstar(50.0));

/// The default viewing conditions, as a shared reference.
fn default_vc() -> &'static ViewingConditions {
    &DEFAULT_VIEWING_CONDITIONS
}

/// Namespace for the ported `utils/MathUtils.java` static methods.
pub struct MathUtils;

impl MathUtils {
    /// The signum function: 1 if `num` > 0, -1 if `num` < 0, 0 if `num` == 0.
    ///
    /// Like the Java original, NaN compares false against both and therefore
    /// returns 1.
    pub fn signum(num: f64) -> i32 {
        if num < 0.0 {
            -1
        } else if num == 0.0 {
            0
        } else {
            1
        }
    }

    /// Linear interpolation: `start` if `amount` == 0, `stop` if `amount` == 1.
    pub fn lerp(start: f64, stop: f64, amount: f64) -> f64 {
        (1.0 - amount) * start + amount * stop
    }

    /// Clamps an integer between two integers.
    pub fn clamp_int(min: i32, max: i32, input: i32) -> i32 {
        if input < min {
            min
        } else if input > max {
            max
        } else {
            input
        }
    }

    /// Clamps a double between two doubles. NaN passes through unchanged,
    /// like the Java original.
    pub fn clamp_double(min: f64, max: f64, input: f64) -> f64 {
        if input < min {
            min
        } else if input > max {
            max
        } else {
            input
        }
    }

    /// Sanitizes a degree measure as an integer to [0, 360).
    pub fn sanitize_degrees_int(degrees: i32) -> i32 {
        let mut degrees = degrees % 360;
        if degrees < 0 {
            degrees += 360;
        }
        degrees
    }

    /// Sanitizes a degree measure as a double to [0, 360).
    pub fn sanitize_degrees_double(degrees: f64) -> f64 {
        let mut degrees = degrees % 360.0;
        if degrees < 0.0 {
            degrees += 360.0;
        }
        degrees
    }

    /// Sign of direction change needed to travel from one angle to another.
    /// For angles 180 degrees apart, 1.0 is returned.
    pub fn rotation_direction(from: f64, to: f64) -> f64 {
        let increasing_difference = Self::sanitize_degrees_double(to - from);
        if increasing_difference <= 180.0 {
            1.0
        } else {
            -1.0
        }
    }

    /// Distance of two points on a circle, represented using degrees.
    pub fn difference_degrees(a: f64, b: f64) -> f64 {
        180.0 - ((a - b).abs() - 180.0).abs()
    }

    /// Multiplies a 1x3 row vector with a 3x3 matrix.
    pub fn matrix_multiply(row: [f64; 3], matrix: [[f64; 3]; 3]) -> [f64; 3] {
        [
            row[0] * matrix[0][0] + row[1] * matrix[0][1] + row[2] * matrix[0][2],
            row[0] * matrix[1][0] + row[1] * matrix[1][1] + row[2] * matrix[1][2],
            row[0] * matrix[2][0] + row[1] * matrix[2][1] + row[2] * matrix[2][2],
        ]
    }
}

/// Namespace for the ported `utils/ColorUtils.java` static methods: color
/// science constants and color space conversions that aren't HCT or CAM16.
pub struct ColorUtils;

impl ColorUtils {
    /// Converts a color from RGB components to ARGB format (opaque alpha).
    /// Out-of-range components are masked with `& 0xFF`, like the Java
    /// original.
    pub fn argb_from_rgb(red: i32, green: i32, blue: i32) -> u32 {
        let r = (red & 0xFF) as u32;
        let g = (green & 0xFF) as u32;
        let b = (blue & 0xFF) as u32;
        (0xFF << 24) | (r << 16) | (g << 8) | b
    }

    /// Converts a color from linear RGB components (0..=100 each) to ARGB.
    pub fn argb_from_linrgb(linrgb: [f64; 3]) -> u32 {
        let r = Self::delinearized(linrgb[0]);
        let g = Self::delinearized(linrgb[1]);
        let b = Self::delinearized(linrgb[2]);
        Self::argb_from_rgb(r, g, b)
    }

    /// Returns the alpha component of a color in ARGB format.
    pub fn alpha_from_argb(argb: u32) -> u32 {
        (argb >> 24) & 0xFF
    }

    /// Returns the red component of a color in ARGB format.
    pub fn red_from_argb(argb: u32) -> u32 {
        (argb >> 16) & 0xFF
    }

    /// Returns the green component of a color in ARGB format.
    pub fn green_from_argb(argb: u32) -> u32 {
        (argb >> 8) & 0xFF
    }

    /// Returns the blue component of a color in ARGB format.
    pub fn blue_from_argb(argb: u32) -> u32 {
        argb & 0xFF
    }

    /// Returns whether a color in ARGB format is opaque.
    pub fn is_opaque(argb: u32) -> bool {
        Self::alpha_from_argb(argb) >= 255
    }

    /// Converts a color from XYZ to ARGB.
    pub fn argb_from_xyz(x: f64, y: f64, z: f64) -> u32 {
        let matrix = XYZ_TO_SRGB;
        let linear_r = matrix[0][0] * x + matrix[0][1] * y + matrix[0][2] * z;
        let linear_g = matrix[1][0] * x + matrix[1][1] * y + matrix[1][2] * z;
        let linear_b = matrix[2][0] * x + matrix[2][1] * y + matrix[2][2] * z;
        let r = Self::delinearized(linear_r);
        let g = Self::delinearized(linear_g);
        let b = Self::delinearized(linear_b);
        Self::argb_from_rgb(r, g, b)
    }

    /// Converts a color from ARGB to XYZ.
    pub fn xyz_from_argb(argb: u32) -> [f64; 3] {
        let r = Self::linearized(Self::red_from_argb(argb));
        let g = Self::linearized(Self::green_from_argb(argb));
        let b = Self::linearized(Self::blue_from_argb(argb));
        MathUtils::matrix_multiply([r, g, b], SRGB_TO_XYZ)
    }

    /// Converts a color represented in Lab color space into an ARGB integer.
    pub fn argb_from_lab(l: f64, a: f64, b: f64) -> u32 {
        let white_point = WHITE_POINT_D65;
        let fy = (l + 16.0) / 116.0;
        let fx = a / 500.0 + fy;
        let fz = fy - b / 200.0;
        let x_normalized = lab_invf(fx);
        let y_normalized = lab_invf(fy);
        let z_normalized = lab_invf(fz);
        let x = x_normalized * white_point[0];
        let y = y_normalized * white_point[1];
        let z = z_normalized * white_point[2];
        Self::argb_from_xyz(x, y, z)
    }

    /// Converts a color from ARGB representation to L*a*b* representation.
    pub fn lab_from_argb(argb: u32) -> [f64; 3] {
        let linear_r = Self::linearized(Self::red_from_argb(argb));
        let linear_g = Self::linearized(Self::green_from_argb(argb));
        let linear_b = Self::linearized(Self::blue_from_argb(argb));
        let matrix = SRGB_TO_XYZ;
        let x = matrix[0][0] * linear_r + matrix[0][1] * linear_g + matrix[0][2] * linear_b;
        let y = matrix[1][0] * linear_r + matrix[1][1] * linear_g + matrix[1][2] * linear_b;
        let z = matrix[2][0] * linear_r + matrix[2][1] * linear_g + matrix[2][2] * linear_b;
        let white_point = WHITE_POINT_D65;
        let x_normalized = x / white_point[0];
        let y_normalized = y / white_point[1];
        let z_normalized = z / white_point[2];
        let fx = lab_f(x_normalized);
        let fy = lab_f(y_normalized);
        let fz = lab_f(z_normalized);
        let l = 116.0 * fy - 16.0;
        let a = 500.0 * (fx - fy);
        let b = 200.0 * (fy - fz);
        [l, a, b]
    }

    /// Converts an L* value to an ARGB representation (grayscale color with
    /// lightness matching `lstar`).
    pub fn argb_from_lstar(lstar: f64) -> u32 {
        let y = Self::y_from_lstar(lstar);
        let component = Self::delinearized(y);
        Self::argb_from_rgb(component, component, component)
    }

    /// Computes the L* value of a color in ARGB representation.
    pub fn lstar_from_argb(argb: u32) -> f64 {
        let y = Self::xyz_from_argb(argb)[1];
        116.0 * lab_f(y / 100.0) - 16.0
    }

    /// Converts an L* value to a Y value (relative luminance in XYZ).
    pub fn y_from_lstar(lstar: f64) -> f64 {
        100.0 * lab_invf((lstar + 16.0) / 116.0)
    }

    /// Converts a Y value (relative luminance in XYZ) to an L* value.
    pub fn lstar_from_y(y: f64) -> f64 {
        lab_f(y / 100.0) * 116.0 - 16.0
    }

    /// Linearizes an RGB component (sRGB EOTF).
    ///
    /// * `rgb_component`: 0 <= component <= 255, represents R/G/B channel.
    /// * Returns 0.0 <= output <= 100.0, the channel in linear RGB space.
    pub fn linearized(rgb_component: u32) -> f64 {
        let normalized = f64::from(rgb_component) / 255.0;
        if normalized <= 0.040449936 {
            normalized / 12.92 * 100.0
        } else {
            ((normalized + 0.055) / 1.055).powf(2.4) * 100.0
        }
    }

    /// Delinearizes an RGB component (inverse sRGB EOTF), with Java's
    /// rounding and clamping behavior.
    ///
    /// * `rgb_component`: 0.0 <= component <= 100.0, linear R/G/B channel.
    /// * Returns 0 <= output <= 255, the channel in regular RGB space.
    ///
    /// Java computes `clampInt(0, 255, (int) Math.round(delinearized *
    /// 255.0))`: `Math.round` returns a `long` (half toward +infinity, NaN →
    /// 0, ±infinity → `Long.MIN`/`MAX_VALUE`) and the `(int)` cast then
    /// *wraps* to the low 32 bits. [`java_round_long`] plus `as i32`
    /// reproduces both steps exactly.
    pub fn delinearized(rgb_component: f64) -> i32 {
        let normalized = rgb_component / 100.0;
        let delinearized = if normalized <= 0.0031308 {
            normalized * 12.92
        } else {
            1.055 * normalized.powf(1.0 / 2.4) - 0.055
        };
        let rounded = java_round_long(delinearized * 255.0) as i32;
        MathUtils::clamp_int(0, 255, rounded)
    }

    /// Returns the standard white point; white on a sunny day (D65).
    pub fn white_point_d65() -> [f64; 3] {
        WHITE_POINT_D65
    }

    /// Relative luminance (Y in XYZ, 0..=100) of an ARGB color.
    ///
    /// Addition: not present in `ColorUtils` at the pinned revision; added
    /// because the legibility/contrast slices need it.
    pub fn luminance(argb: u32) -> f64 {
        Self::xyz_from_argb(argb)[1]
    }
}

/// Namespace for the ported `contrast/Contrast.java` static methods.
///
/// Contrast ratio is calculated using XYZ's Y. When linearized to match human
/// perception, Y becomes HCT's tone and L*a*b*'s L*.
pub struct Contrast;

impl Contrast {
    /// The minimum contrast ratio of two colors.
    pub const RATIO_MIN: f64 = 1.0;
    /// The maximum contrast ratio of two colors (lighter 100, darker 0).
    pub const RATIO_MAX: f64 = 21.0;
    /// Contrast ratio 3.0.
    pub const RATIO_30: f64 = 3.0;
    /// Contrast ratio 4.5.
    pub const RATIO_45: f64 = 4.5;
    /// Contrast ratio 7.0.
    pub const RATIO_70: f64 = 7.0;

    /// When the desired contrast ratio and the result contrast ratio differ by
    /// more than this amount, an error value is returned. 0.04 was selected
    /// because it ensures the resulting ratio rounds to the same tenth.
    const CONTRAST_RATIO_EPSILON: f64 = 0.04;
    /// Generous gamut-mapping tolerance for luminance-returning methods; see
    /// the Java original's comment in `lighter(tone, ratio)`.
    const LUMINANCE_GAMUT_MAP_TOLERANCE: f64 = 0.4;

    /// Contrast ratio of two Y values (relative luminances). The equation is
    /// `(lighter + 5) / (darker + 5)`; ranges from 1 to 21.
    pub fn ratio_of_ys(y1: f64, y2: f64) -> f64 {
        let lighter = java_max(y1, y2);
        let darker = if lighter == y2 { y1 } else { y2 };
        (lighter + 5.0) / (darker + 5.0)
    }

    /// Contrast ratio of two tones (T in HCT, L* in L*a*b*).
    ///
    /// Like the Java original at the pinned revision, tones are *not* clamped
    /// here (the TypeScript port at the same revision clamps; Java does not).
    pub fn ratio_of_tones(t1: f64, t2: f64) -> f64 {
        Self::ratio_of_ys(ColorUtils::y_from_lstar(t1), ColorUtils::y_from_lstar(t2))
    }

    /// Returns a tone >= `tone` that ensures `ratio` with the input tone, or
    /// -1.0 if the ratio cannot be achieved.
    // Keep the Java original's comparison form: `!(0.0..=100.0).contains(..)`
    // would treat NaN differently (Java's `tone < 0.0 || tone > 100.0` is
    // false for NaN and lets the NaN math proceed).
    #[allow(clippy::manual_range_contains)]
    pub fn lighter(tone: f64, ratio: f64) -> f64 {
        if tone < 0.0 || tone > 100.0 {
            return -1.0;
        }
        // Invert the contrast ratio equation to determine lighter Y given a
        // ratio and darker Y.
        let dark_y = ColorUtils::y_from_lstar(tone);
        let light_y = ratio * (dark_y + 5.0) - 5.0;
        if light_y < 0.0 || light_y > 100.0 {
            return -1.0;
        }
        let real_contrast = Self::ratio_of_ys(light_y, dark_y);
        let delta = (real_contrast - ratio).abs();
        if real_contrast < ratio && delta > Self::CONTRAST_RATIO_EPSILON {
            return -1.0;
        }
        let return_value = ColorUtils::lstar_from_y(light_y) + Self::LUMINANCE_GAMUT_MAP_TOLERANCE;
        // Important validation step; functions it is calling may change
        // implementation (NOMUTANTS in the Java original).
        if return_value < 0.0 || return_value > 100.0 {
            return -1.0;
        }
        return_value
    }

    /// Tone >= `tone` that ensures `ratio`. 100.0 if the ratio cannot be
    /// achieved. Unsafe: the in-bounds return value may not reach the desired
    /// ratio.
    pub fn lighter_unsafe(tone: f64, ratio: f64) -> f64 {
        let lighter_safe = Self::lighter(tone, ratio);
        if lighter_safe < 0.0 {
            100.0
        } else {
            lighter_safe
        }
    }

    /// Returns a tone <= `tone` that ensures `ratio` with the input tone, or
    /// -1.0 if the ratio cannot be achieved.
    // See [`Contrast::lighter`] for why the Java comparison form is kept.
    #[allow(clippy::manual_range_contains)]
    pub fn darker(tone: f64, ratio: f64) -> f64 {
        if tone < 0.0 || tone > 100.0 {
            return -1.0;
        }
        // Invert the contrast ratio equation to determine darker Y given a
        // ratio and lighter Y.
        let light_y = ColorUtils::y_from_lstar(tone);
        let dark_y = (light_y + 5.0) / ratio - 5.0;
        if dark_y < 0.0 || dark_y > 100.0 {
            return -1.0;
        }
        let real_contrast = Self::ratio_of_ys(light_y, dark_y);
        let delta = (real_contrast - ratio).abs();
        if real_contrast < ratio && delta > Self::CONTRAST_RATIO_EPSILON {
            return -1.0;
        }
        let return_value = ColorUtils::lstar_from_y(dark_y) - Self::LUMINANCE_GAMUT_MAP_TOLERANCE;
        if return_value < 0.0 || return_value > 100.0 {
            return -1.0;
        }
        return_value
    }

    /// Tone <= `tone` that ensures `ratio`. 0.0 if the ratio cannot be
    /// achieved. Unsafe: the in-bounds return value may not reach the desired
    /// ratio.
    pub fn darker_unsafe(tone: f64, ratio: f64) -> f64 {
        let darker_safe = Self::darker(tone, ratio);
        java_max(0.0, darker_safe)
    }
}

/// In traditional color spaces, a color can be identified solely by the
/// observer's measurement of the color. Color appearance models such as CAM16
/// also use information about the environment where the color was observed,
/// known as the viewing conditions.
///
/// This struct caches intermediate values of the CAM16 conversion process
/// that depend only on viewing conditions, enabling speed ups. Ported from
/// `hct/ViewingConditions.java`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewingConditions {
    n: f64,
    aw: f64,
    nbb: f64,
    ncb: f64,
    c: f64,
    nc: f64,
    rgb_d: [f64; 3],
    fl: f64,
    fl_root: f64,
    z: f64,
}

impl ViewingConditions {
    /// Create ViewingConditions from a simple, physically relevant, set of
    /// parameters.
    ///
    /// * `white_point`: white point, measured in the XYZ color space.
    ///   Default = D65, or sunny day afternoon.
    /// * `adapting_luminance`: the luminance of the adapting field.
    ///   Informally, how bright it is in the room where the color is viewed.
    ///   Can be calculated from lux by multiplying lux by 0.0586. Default =
    ///   11.72, or 200 lux.
    /// * `background_lstar`: the lightness of the area surrounding the color,
    ///   measured by L* in L*a*b*. Default = 50.0. Values below 0.1 are
    ///   clamped to 0.1 (a background of pure black is non-physical and leads
    ///   to infinities).
    /// * `surround`: a general description of the lighting surrounding the
    ///   color. 0 is pitch dark, 1.0 is a dimly lit room, 2.0 means there is
    ///   no difference between the lighting on the color and around it.
    ///   Default = 2.0.
    /// * `discounting_illuminant`: whether the eye accounts for the tint of
    ///   the ambient lighting. Default = false (the eye does not perform this
    ///   process on self-luminous objects like displays).
    pub fn make(
        white_point: [f64; 3],
        adapting_luminance: f64,
        background_lstar: f64,
        surround: f64,
        discounting_illuminant: bool,
    ) -> ViewingConditions {
        // A background of pure black is non-physical and leads to infinities
        // that represent the idea that any color viewed in pure black can't
        // be seen.
        let background_lstar = java_max(0.1, background_lstar);
        // Transform white point XYZ to 'cone'/'rgb' responses.
        let matrix = XYZ_TO_CAM16RGB;
        let r_w = white_point[0] * matrix[0][0]
            + white_point[1] * matrix[0][1]
            + white_point[2] * matrix[0][2];
        let g_w = white_point[0] * matrix[1][0]
            + white_point[1] * matrix[1][1]
            + white_point[2] * matrix[1][2];
        let b_w = white_point[0] * matrix[2][0]
            + white_point[1] * matrix[2][1]
            + white_point[2] * matrix[2][2];
        let f = 0.8 + (surround / 10.0);
        let c = if f >= 0.9 {
            MathUtils::lerp(0.59, 0.69, (f - 0.9) * 10.0)
        } else {
            MathUtils::lerp(0.525, 0.59, (f - 0.8) * 10.0)
        };
        let d = if discounting_illuminant {
            1.0
        } else {
            f * (1.0 - 1.0 / 3.6 * ((-adapting_luminance - 42.0) / 92.0).exp())
        };
        let d = MathUtils::clamp_double(0.0, 1.0, d);
        let nc = f;
        let rgb_d = [
            d * (100.0 / r_w) + 1.0 - d,
            d * (100.0 / g_w) + 1.0 - d,
            d * (100.0 / b_w) + 1.0 - d,
        ];
        let k = 1.0 / (5.0 * adapting_luminance + 1.0);
        let k4 = k * k * k * k;
        let k4f = 1.0 - k4;
        let fl = k4 * adapting_luminance + 0.1 * k4f * k4f * (5.0 * adapting_luminance).cbrt();
        let n = ColorUtils::y_from_lstar(background_lstar) / white_point[1];
        let z = 1.48 + n.sqrt();
        let nbb = 0.725 / n.powf(0.2);
        let ncb = nbb;
        let rgb_a_factors = [
            (fl * rgb_d[0] * r_w / 100.0).powf(0.42),
            (fl * rgb_d[1] * g_w / 100.0).powf(0.42),
            (fl * rgb_d[2] * b_w / 100.0).powf(0.42),
        ];
        let rgb_a = [
            400.0 * rgb_a_factors[0] / (rgb_a_factors[0] + 27.13),
            400.0 * rgb_a_factors[1] / (rgb_a_factors[1] + 27.13),
            400.0 * rgb_a_factors[2] / (rgb_a_factors[2] + 27.13),
        ];
        let aw = (2.0 * rgb_a[0] + rgb_a[1] + 0.05 * rgb_a[2]) * nbb;
        ViewingConditions {
            n,
            aw,
            nbb,
            ncb,
            c,
            nc,
            rgb_d,
            fl,
            fl_root: fl.powf(0.25),
            z,
        }
    }

    /// Create sRGB-like viewing conditions with a custom background L*.
    ///
    /// Default viewing conditions have an L* of 50, midgray.
    pub fn default_with_background_lstar(lstar: f64) -> ViewingConditions {
        ViewingConditions::make(
            ColorUtils::white_point_d65(),
            200.0 / PI * ColorUtils::y_from_lstar(50.0) / 100.0,
            lstar,
            2.0,
            false,
        )
    }

    /// Intermediate value of the CAM16 conversion process; see the CAM16
    /// specification (Fairchild, "Color Appearance Models") for the full
    /// meaning of these shorthand names.
    pub fn n(&self) -> f64 {
        self.n
    }

    /// Achieved white point response (`aw`).
    pub fn aw(&self) -> f64 {
        self.aw
    }

    /// Brightness induction factor (`nbb`).
    pub fn nbb(&self) -> f64 {
        self.nbb
    }

    /// Chromatic induction factor (`ncb`).
    pub fn ncb(&self) -> f64 {
        self.ncb
    }

    /// Exponent impact factor (`c`).
    pub fn c(&self) -> f64 {
        self.c
    }

    /// Chromatic induction factor (`nc`).
    pub fn nc(&self) -> f64 {
        self.nc
    }

    /// RGB discounting factors (`rgbD`).
    pub fn rgb_d(&self) -> [f64; 3] {
        self.rgb_d
    }

    /// Luminance-level adaptation factor (`fl`).
    pub fn fl(&self) -> f64 {
        self.fl
    }

    /// Fourth root of [`ViewingConditions::fl`].
    pub fn fl_root(&self) -> f64 {
        self.fl_root
    }

    /// Base exponent (`z`).
    pub fn z(&self) -> f64 {
        self.z
    }
}

impl Default for ViewingConditions {
    /// sRGB-like default viewing conditions (`ViewingConditions.DEFAULT` in
    /// Java): D65 white point, 200 lux adapting luminance, background L* 50,
    /// surround 2.0, no discounting illuminant.
    fn default() -> Self {
        *DEFAULT_VIEWING_CONDITIONS
    }
}

/// CAM16, a color appearance model. Colors are not just defined by their hex
/// code, but rather, a hex code and viewing conditions.
///
/// CAM16 instances also have coordinates in the CAM16-UCS space, called J*,
/// a*, b*, or jstar, astar, bstar in code. CAM16-UCS is included in the CAM16
/// specification, and should be used when measuring distances between colors.
///
/// For example, white under the traditional assumption of a midday sun white
/// point is accurately measured as a slightly chromatic blue by CAM16.
/// (roughly, hue 203, chroma 3, lightness 100)
///
/// Ported from `hct/Cam16.java`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cam16 {
    hue: f64,
    chroma: f64,
    j: f64,
    q: f64,
    m: f64,
    s: f64,
    jstar: f64,
    astar: f64,
    bstar: f64,
}

impl Cam16 {
    /// Distance between two CAM16 colors in CAM16-UCS space, like a delta E
    /// equation in L*a*b*.
    pub fn distance(&self, other: &Cam16) -> f64 {
        let d_j = self.jstar - other.jstar;
        let d_a = self.astar - other.astar;
        let d_b = self.bstar - other.bstar;
        let d_e_prime = (d_j * d_j + d_a * d_a + d_b * d_b).sqrt();
        1.41 * d_e_prime.powf(0.63)
    }

    /// Hue in CAM16.
    pub fn hue(&self) -> f64 {
        self.hue
    }

    /// Chroma in CAM16.
    pub fn chroma(&self) -> f64 {
        self.chroma
    }

    /// Lightness in CAM16.
    pub fn j(&self) -> f64 {
        self.j
    }

    /// Brightness in CAM16. Prefer lightness: brightness is an absolute
    /// quantity (a sheet of white paper is much brighter viewed in sunlight
    /// than in indoor light, but it is the lightest object under any
    /// lighting).
    pub fn q(&self) -> f64 {
        self.q
    }

    /// Colorfulness in CAM16. Prefer chroma: colorfulness is an absolute
    /// quantity.
    pub fn m(&self) -> f64 {
        self.m
    }

    /// Saturation in CAM16: colorfulness in proportion to brightness. Prefer
    /// chroma, which measures colorfulness relative to white.
    pub fn s(&self) -> f64 {
        self.s
    }

    /// Lightness coordinate in CAM16-UCS.
    pub fn jstar(&self) -> f64 {
        self.jstar
    }

    /// a* coordinate in CAM16-UCS.
    pub fn astar(&self) -> f64 {
        self.astar
    }

    /// b* coordinate in CAM16-UCS.
    pub fn bstar(&self) -> f64 {
        self.bstar
    }

    /// Create a CAM16 color from a color, assuming the color was viewed in
    /// default viewing conditions.
    ///
    /// * `argb`: ARGB representation of a color. The alpha channel is ignored.
    pub fn from_int(argb: u32) -> Cam16 {
        Self::from_int_in_viewing_conditions(argb, default_vc())
    }

    /// Create a CAM16 color from a color in defined viewing conditions.
    ///
    /// The RGB => XYZ conversion matrix elements are derived scientific
    /// constants; keeping the values the same and accurate across
    /// implementations takes precedence over runtime floating point
    /// imprecision.
    pub fn from_int_in_viewing_conditions(
        argb: u32,
        viewing_conditions: &ViewingConditions,
    ) -> Cam16 {
        // Transform ARGB int to XYZ.
        let red = (argb & 0x00FF_0000) >> 16;
        let green = (argb & 0x0000_FF00) >> 8;
        let blue = argb & 0x0000_00FF;
        let red_l = ColorUtils::linearized(red);
        let green_l = ColorUtils::linearized(green);
        let blue_l = ColorUtils::linearized(blue);
        let x = 0.41233895 * red_l + 0.35762064 * green_l + 0.18051042 * blue_l;
        let y = 0.2126 * red_l + 0.7152 * green_l + 0.0722 * blue_l;
        let z = 0.01932141 * red_l + 0.11916382 * green_l + 0.95034478 * blue_l;
        Self::from_xyz_in_viewing_conditions(x, y, z, viewing_conditions)
    }

    /// Create a CAM16 color from XYZ coordinates in defined viewing
    /// conditions.
    pub fn from_xyz_in_viewing_conditions(
        x: f64,
        y: f64,
        z: f64,
        viewing_conditions: &ViewingConditions,
    ) -> Cam16 {
        let vc = viewing_conditions;
        // Transform XYZ to 'cone'/'rgb' responses.
        let matrix = XYZ_TO_CAM16RGB;
        let r_t = x * matrix[0][0] + y * matrix[0][1] + z * matrix[0][2];
        let g_t = x * matrix[1][0] + y * matrix[1][1] + z * matrix[1][2];
        let b_t = x * matrix[2][0] + y * matrix[2][1] + z * matrix[2][2];

        // Discount illuminant.
        let r_d = vc.rgb_d[0] * r_t;
        let g_d = vc.rgb_d[1] * g_t;
        let b_d = vc.rgb_d[2] * b_t;

        // Chromatic adaptation.
        let r_af = (vc.fl * r_d.abs() / 100.0).powf(0.42);
        let g_af = (vc.fl * g_d.abs() / 100.0).powf(0.42);
        let b_af = (vc.fl * b_d.abs() / 100.0).powf(0.42);
        let r_a = math_signum(r_d) * 400.0 * r_af / (r_af + 27.13);
        let g_a = math_signum(g_d) * 400.0 * g_af / (g_af + 27.13);
        let b_a = math_signum(b_d) * 400.0 * b_af / (b_af + 27.13);

        // redness-greenness
        let a = (11.0 * r_a + -12.0 * g_a + b_a) / 11.0;
        // yellowness-blueness
        let b = (r_a + g_a - 2.0 * b_a) / 9.0;

        // auxiliary components
        let u = (20.0 * r_a + 20.0 * g_a + 21.0 * b_a) / 20.0;
        let p2 = (40.0 * r_a + 20.0 * g_a + b_a) / 20.0;

        // hue
        let atan2 = b.atan2(a);
        let atan_degrees = to_degrees(atan2);
        let hue = MathUtils::sanitize_degrees_double(atan_degrees);
        let hue_radians = to_radians(hue);

        // achromatic response to color
        let ac = p2 * vc.nbb;

        // CAM16 lightness and brightness
        let j = 100.0 * (ac / vc.aw).powf(vc.c * vc.z);
        let q = 4.0 / vc.c * (j / 100.0).sqrt() * (vc.aw + 4.0) * vc.fl_root;

        // CAM16 chroma, colorfulness, and saturation.
        let hue_prime = if hue < 20.14 { hue + 360.0 } else { hue };
        let e_hue = 0.25 * ((to_radians(hue_prime) + 2.0).cos() + 3.8);
        let p1 = 50000.0 / 13.0 * e_hue * vc.nc * vc.ncb;
        let t = p1 * a.hypot(b) / (u + 0.305);
        let alpha = (1.64 - 0.29f64.powf(vc.n)).powf(0.73) * t.powf(0.9);
        // CAM16 chroma, colorfulness, saturation
        let c = alpha * (j / 100.0).sqrt();
        let m = c * vc.fl_root;
        let s = 50.0 * (alpha * vc.c / (vc.aw + 4.0)).sqrt();

        // CAM16-UCS components
        let jstar = (1.0 + 100.0 * 0.007) * j / (1.0 + 0.007 * j);
        let mstar = 1.0 / 0.0228 * (0.0228 * m).ln_1p();
        let astar = mstar * hue_radians.cos();
        let bstar = mstar * hue_radians.sin();

        Cam16 {
            hue,
            chroma: c,
            j,
            q,
            m,
            s,
            jstar,
            astar,
            bstar,
        }
    }

    /// Create a CAM16 color from CAM16 lightness, chroma, and hue, in default
    /// viewing conditions.
    pub fn from_jch(j: f64, c: f64, h: f64) -> Cam16 {
        Self::from_jch_in_viewing_conditions(j, c, h, default_vc())
    }

    /// All of the CAM16 dimensions can be calculated from 3 of the dimensions;
    /// this constructor computes the remaining ones from J, C, and hue.
    fn from_jch_in_viewing_conditions(
        j: f64,
        c: f64,
        h: f64,
        viewing_conditions: &ViewingConditions,
    ) -> Cam16 {
        let vc = viewing_conditions;
        let q = 4.0 / vc.c * (j / 100.0).sqrt() * (vc.aw + 4.0) * vc.fl_root;
        let m = c * vc.fl_root;
        let alpha = c / (j / 100.0).sqrt();
        let s = 50.0 * (alpha * vc.c / (vc.aw + 4.0)).sqrt();

        let hue_radians = to_radians(h);
        let jstar = (1.0 + 100.0 * 0.007) * j / (1.0 + 0.007 * j);
        let mstar = 1.0 / 0.0228 * (0.0228 * m).ln_1p();
        let astar = mstar * hue_radians.cos();
        let bstar = mstar * hue_radians.sin();
        Cam16 {
            hue: h,
            chroma: c,
            j,
            q,
            m,
            s,
            jstar,
            astar,
            bstar,
        }
    }

    /// Create a CAM16 color from CAM16-UCS coordinates in default viewing
    /// conditions.
    pub fn from_ucs(jstar: f64, astar: f64, bstar: f64) -> Cam16 {
        Self::from_ucs_in_viewing_conditions(jstar, astar, bstar, default_vc())
    }

    /// Create a CAM16 color from CAM16-UCS coordinates in defined viewing
    /// conditions.
    pub fn from_ucs_in_viewing_conditions(
        jstar: f64,
        astar: f64,
        bstar: f64,
        viewing_conditions: &ViewingConditions,
    ) -> Cam16 {
        let m = astar.hypot(bstar);
        let m2 = (m * 0.0228).exp_m1() / 0.0228;
        let c = m2 / viewing_conditions.fl_root;
        let mut h = bstar.atan2(astar) * (180.0 / PI);
        if h < 0.0 {
            h += 360.0;
        }
        let j = jstar / (1.0 - (jstar - 100.0) * 0.007);
        Self::from_jch_in_viewing_conditions(j, c, h, viewing_conditions)
    }

    /// ARGB representation of the color. Assumes the color was viewed in
    /// default viewing conditions, which are near-identical to the default
    /// viewing conditions for sRGB.
    pub fn to_int(&self) -> u32 {
        self.viewed(default_vc())
    }

    /// ARGB representation of the color, in defined viewing conditions.
    pub fn viewed(&self, viewing_conditions: &ViewingConditions) -> u32 {
        let xyz = self.xyz_in_viewing_conditions(viewing_conditions);
        ColorUtils::argb_from_xyz(xyz[0], xyz[1], xyz[2])
    }

    /// XYZ coordinates of the color in defined viewing conditions.
    pub fn xyz_in_viewing_conditions(&self, viewing_conditions: &ViewingConditions) -> [f64; 3] {
        let vc = viewing_conditions;
        let alpha = if self.chroma == 0.0 || self.j == 0.0 {
            0.0
        } else {
            self.chroma / (self.j / 100.0).sqrt()
        };

        let t = (alpha / (1.64 - 0.29f64.powf(vc.n)).powf(0.73)).powf(1.0 / 0.9);
        let h_rad = to_radians(self.hue);

        let e_hue = 0.25 * ((h_rad + 2.0).cos() + 3.8);
        let ac = vc.aw * (self.j / 100.0).powf(1.0 / vc.c / vc.z);
        let p1 = e_hue * (50000.0 / 13.0) * vc.nc * vc.ncb;
        let p2 = ac / vc.nbb;

        let h_sin = h_rad.sin();
        let h_cos = h_rad.cos();

        let gamma = 23.0 * (p2 + 0.305) * t / (23.0 * p1 + 11.0 * t * h_cos + 108.0 * t * h_sin);
        let a = gamma * h_cos;
        let b = gamma * h_sin;
        let r_a = (460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0;
        let g_a = (460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0;
        let b_a = (460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0;

        let r_c_base = java_max(0.0, 27.13 * r_a.abs() / (400.0 - r_a.abs()));
        let r_c = math_signum(r_a) * (100.0 / vc.fl) * r_c_base.powf(1.0 / 0.42);
        let g_c_base = java_max(0.0, 27.13 * g_a.abs() / (400.0 - g_a.abs()));
        let g_c = math_signum(g_a) * (100.0 / vc.fl) * g_c_base.powf(1.0 / 0.42);
        let b_c_base = java_max(0.0, 27.13 * b_a.abs() / (400.0 - b_a.abs()));
        let b_c = math_signum(b_a) * (100.0 / vc.fl) * b_c_base.powf(1.0 / 0.42);
        let r_f = r_c / vc.rgb_d[0];
        let g_f = g_c / vc.rgb_d[1];
        let b_f = b_c / vc.rgb_d[2];

        let matrix = CAM16RGB_TO_XYZ;
        let x = r_f * matrix[0][0] + g_f * matrix[0][1] + b_f * matrix[0][2];
        let y = r_f * matrix[1][0] + g_f * matrix[1][1] + b_f * matrix[1][2];
        let z = r_f * matrix[2][0] + g_f * matrix[2][1] + b_f * matrix[2][2];

        [x, y, z]
    }
}

/// Internals of the ported `hct/HctSolver.java` (the file is auto-generated
/// upstream; the search logic is ported exactly).
mod solver {
    use super::*;
    pub const SCALED_DISCOUNT_FROM_LINRGB: [[f64; 3]; 3] = [
        [
            0.001200833568784504,
            0.002389694492170889,
            0.0002795742885861124,
        ],
        [
            0.0005891086651375999,
            0.0029785502573438758,
            0.0003270666104008398,
        ],
        [
            0.00010146692491640572,
            0.0005364214359186694,
            0.0032979401770712076,
        ],
    ];

    pub const LINRGB_FROM_SCALED_DISCOUNT: [[f64; 3]; 3] = [
        [1373.2198709594231, -1100.4251190754821, -7.278681089101213],
        [-271.815969077903, 559.6580465940733, -32.46047482791194],
        [1.9622899599665666, -57.173814538844006, 308.7233197812385],
    ];

    pub const Y_FROM_LINRGB: [f64; 3] = [0.2126, 0.7152, 0.0722];

    pub const CRITICAL_PLANES: [f64; 255] = [
        0.015176349177441876,
        0.045529047532325624,
        0.07588174588720938,
        0.10623444424209313,
        0.13658714259697685,
        0.16693984095186062,
        0.19729253930674434,
        0.2276452376616281,
        0.2579979360165119,
        0.28835063437139563,
        0.3188300904430532,
        0.350925934958123,
        0.3848314933096426,
        0.42057480301049466,
        0.458183274052838,
        0.4976837250274023,
        0.5391024159806381,
        0.5824650784040898,
        0.6277969426914107,
        0.6751227633498623,
        0.7244668422128921,
        0.775853049866786,
        0.829304845476233,
        0.8848452951698498,
        0.942497089126609,
        1.0022825574869039,
        1.0642236851973577,
        1.1283421258858297,
        1.1946592148522128,
        1.2631959812511864,
        1.3339731595349034,
        1.407011200216447,
        1.4823302800086415,
        1.5599503113873272,
        1.6398909516233677,
        1.7221716113234105,
        1.8068114625156377,
        1.8938294463134073,
        1.9832442801866852,
        2.075074464868551,
        2.1693382909216234,
        2.2660538449872063,
        2.36523901573795,
        2.4669114995532007,
        2.5710888059345764,
        2.6777882626779785,
        2.7870270208169257,
        2.898822059350997,
        3.0131901897720907,
        3.1301480604002863,
        3.2497121605402226,
        3.3718988244681087,
        3.4967242352587946,
        3.624204428461639,
        3.754355295633311,
        3.887192587735158,
        4.022731918402185,
        4.160988767090289,
        4.301978482107941,
        4.445716283538092,
        4.592217266055746,
        4.741496401646282,
        4.893568542229298,
        5.048448422192488,
        5.20615066083972,
        5.3666897647573375,
        5.5300801301023865,
        5.696336044816294,
        5.865471690767354,
        6.037501145825082,
        6.212438385869475,
        6.390297286737924,
        6.571091626112461,
        6.7548350853498045,
        6.941541251256611,
        7.131223617812143,
        7.323895587840543,
        7.5195704746346665,
        7.7182615035334345,
        7.919981813454504,
        8.124744458384042,
        8.332562408825165,
        8.543448553206703,
        8.757415699253682,
        8.974476575321063,
        9.194643831691977,
        9.417930041841839,
        9.644347703669503,
        9.873909240696694,
        10.106627003236781,
        10.342513269534024,
        10.58158024687427,
        10.8238400726681,
        11.069304815507364,
        11.317986476196008,
        11.569896988756009,
        11.825048221409341,
        12.083451977536606,
        12.345119996613247,
        12.610063955123938,
        12.878295467455942,
        13.149826086772048,
        13.42466730586372,
        13.702830557985108,
        13.984327217668513,
        14.269168601521828,
        14.55736596900856,
        14.848930523210871,
        15.143873411576273,
        15.44220572664832,
        15.743938506781891,
        16.04908273684337,
        16.35764934889634,
        16.66964922287304,
        16.985093187232053,
        17.30399201960269,
        17.62635644741625,
        17.95219714852476,
        18.281524751807332,
        18.614349837764564,
        18.95068293910138,
        19.290534541298456,
        19.633915083172692,
        19.98083495742689,
        20.331304511189067,
        20.685334046541502,
        21.042933821039977,
        21.404114048223256,
        21.76888489811322,
        22.137256497705877,
        22.50923893145328,
        22.884842241736916,
        23.264076429332462,
        23.6469514538663,
        24.033477234264016,
        24.42366364919083,
        24.817520537484558,
        25.21505769858089,
        25.61628489293138,
        26.021211842414342,
        26.429848230738664,
        26.842203703840827,
        27.258287870275353,
        27.678110301598522,
        28.10168053274597,
        28.529008062403893,
        28.96010235337422,
        29.39497283293396,
        29.83362889318845,
        30.276079891419332,
        30.722335150426627,
        31.172403958865512,
        31.62629557157785,
        32.08401920991837,
        32.54558406207592,
        33.010999283389665,
        33.4802739966603,
        33.953417292456834,
        34.430438229418264,
        34.911345834551085,
        35.39614910352207,
        35.88485700094671,
        36.37747846067349,
        36.87402238606382,
        37.37449765026789,
        37.87891309649659,
        38.38727753828926,
        38.89959975977785,
        39.41588851594697,
        39.93615253289054,
        40.460400508064545,
        40.98864111053629,
        41.520882981230194,
        42.05713473317016,
        42.597404951718396,
        43.141702194811224,
        43.6900349931913,
        44.24241185063697,
        44.798841244188324,
        45.35933162437017,
        45.92389141541209,
        46.49252901546552,
        47.065252796817916,
        47.64207110610409,
        48.22299226451468,
        48.808024568002054,
        49.3971762874833,
        49.9904556690408,
        50.587870934119984,
        51.189430279724725,
        51.79514187861014,
        52.40501387947288,
        53.0190544071392,
        53.637271562750364,
        54.259673423945976,
        54.88626804504493,
        55.517063457223934,
        56.15206766869424,
        56.79128866487574,
        57.43473440856916,
        58.08241284012621,
        58.734331877617365,
        59.39049941699807,
        60.05092333227251,
        60.715611475655585,
        61.38457167773311,
        62.057811747619894,
        62.7353394731159,
        63.417162620860914,
        64.10328893648692,
        64.79372614476921,
        65.48848194977529,
        66.18756403501224,
        66.89098006357258,
        67.59873767827808,
        68.31084450182222,
        69.02730813691093,
        69.74813616640164,
        70.47333615344107,
        71.20291564160104,
        71.93688215501312,
        72.67524319850172,
        73.41800625771542,
        74.16517879925733,
        74.9167682708136,
        75.67278210128072,
        76.43322770089146,
        77.1981124613393,
        77.96744375590167,
        78.74122893956174,
        79.51947534912904,
        80.30219030335869,
        81.08938110306934,
        81.88105503125999,
        82.67721935322541,
        83.4778813166706,
        84.28304815182372,
        85.09272707154808,
        85.90692527145302,
        86.72564993000343,
        87.54890820862819,
        88.3767072518277,
        89.2090541872801,
        90.04595612594655,
        90.88742016217518,
        91.73345337380438,
        92.58406282226491,
        93.43925555268066,
        94.29903859396902,
        95.16341895893969,
        96.03240364439274,
        96.9059996312159,
        97.78421388448044,
        98.6670533535366,
        99.55452497210776,
    ];
    /// Sanitizes a small enough angle in radians; returns a coterminal angle
    /// between 0 and 2pi.
    pub fn sanitize_radians(angle: f64) -> f64 {
        (angle + PI * 8.0) % (PI * 2.0)
    }

    /// Delinearizes an RGB component, returning a floating-point number.
    ///
    /// * `rgb_component`: 0.0 <= component <= 100.0, linear R/G/B channel.
    /// * Returns 0.0 <= output <= 255.0, the channel in regular RGB space.
    pub fn true_delinearized(rgb_component: f64) -> f64 {
        let normalized = rgb_component / 100.0;
        let delinearized = if normalized <= 0.0031308 {
            normalized * 12.92
        } else {
            1.055 * normalized.powf(1.0 / 2.4) - 0.055
        };
        delinearized * 255.0
    }

    pub fn chromatic_adaptation(component: f64) -> f64 {
        let af = component.abs().powf(0.42);
        f64::from(MathUtils::signum(component)) * 400.0 * af / (af + 27.13)
    }

    /// Returns the hue of a linear RGB color in CAM16, in radians.
    pub fn hue_of(linrgb: [f64; 3]) -> f64 {
        let scaled_discount = MathUtils::matrix_multiply(linrgb, SCALED_DISCOUNT_FROM_LINRGB);
        let r_a = chromatic_adaptation(scaled_discount[0]);
        let g_a = chromatic_adaptation(scaled_discount[1]);
        let b_a = chromatic_adaptation(scaled_discount[2]);
        // redness-greenness
        let a = (11.0 * r_a + -12.0 * g_a + b_a) / 11.0;
        // yellowness-blueness
        let b = (r_a + g_a - 2.0 * b_a) / 9.0;
        b.atan2(a)
    }

    pub fn are_in_cyclic_order(a: f64, b: f64, c: f64) -> bool {
        let delta_ab = sanitize_radians(b - a);
        let delta_ac = sanitize_radians(c - a);
        delta_ab < delta_ac
    }

    /// Solves the lerp equation: returns `t` such that
    /// `lerp(source, target, t) == mid`.
    pub fn intercept(source: f64, mid: f64, target: f64) -> f64 {
        (mid - source) / (target - source)
    }

    pub fn lerp_point(source: [f64; 3], t: f64, target: [f64; 3]) -> [f64; 3] {
        [
            source[0] + (target[0] - source[0]) * t,
            source[1] + (target[1] - source[1]) * t,
            source[2] + (target[2] - source[2]) * t,
        ]
    }

    /// Intersects a segment with a plane.
    ///
    /// * `source`: coordinates of point A.
    /// * `coordinate`: the R-, G-, or B-coordinate of the plane.
    /// * `target`: coordinates of point B.
    /// * `axis`: the axis the plane is perpendicular to (0: R, 1: G, 2: B).
    pub fn set_coordinate(
        source: [f64; 3],
        coordinate: f64,
        target: [f64; 3],
        axis: usize,
    ) -> [f64; 3] {
        let t = intercept(source[axis], coordinate, target[axis]);
        lerp_point(source, t, target)
    }

    // Java form kept 1:1 (`0.0 <= x && x <= 100.0`); for NaN it agrees with
    // `RangeInclusive::contains`, but the port mirrors the source verbatim.
    #[allow(clippy::manual_range_contains)]
    pub fn is_bounded(x: f64) -> bool {
        0.0 <= x && x <= 100.0
    }

    /// Returns the nth possible vertex of the polygonal intersection of the
    /// y plane and the RGB cube, in linear RGB coordinates, if it exists.
    /// If this possible vertex lies outside of the cube,
    /// `[-1.0, -1.0, -1.0]` is returned. `0 <= n <= 11`.
    pub fn nth_vertex(y: f64, n: i32) -> [f64; 3] {
        let k_r = Y_FROM_LINRGB[0];
        let k_g = Y_FROM_LINRGB[1];
        let k_b = Y_FROM_LINRGB[2];
        let coord_a = if n % 4 <= 1 { 0.0 } else { 100.0 };
        let coord_b = if n % 2 == 0 { 0.0 } else { 100.0 };
        if n < 4 {
            let g = coord_a;
            let b = coord_b;
            let r = (y - g * k_g - b * k_b) / k_r;
            if is_bounded(r) {
                [r, g, b]
            } else {
                [-1.0, -1.0, -1.0]
            }
        } else if n < 8 {
            let b = coord_a;
            let r = coord_b;
            let g = (y - r * k_r - b * k_b) / k_g;
            if is_bounded(g) {
                [r, g, b]
            } else {
                [-1.0, -1.0, -1.0]
            }
        } else {
            let r = coord_a;
            let g = coord_b;
            let b = (y - r * k_r - g * k_g) / k_b;
            if is_bounded(b) {
                [r, g, b]
            } else {
                [-1.0, -1.0, -1.0]
            }
        }
    }

    /// Finds the segment containing the desired color: two sets of linear RGB
    /// coordinates, each corresponding to an endpoint of the segment
    /// containing the desired color.
    // The initial values mirror the Java original's definite-assignment
    // pattern; the hue defaults are only read on paths where they were
    // overwritten first.
    #[allow(unused_assignments)]
    pub fn bisect_to_segment(y: f64, target_hue: f64) -> [[f64; 3]; 2] {
        let mut left = [-1.0, -1.0, -1.0];
        let mut right = left;
        let mut left_hue = 0.0;
        let mut right_hue = 0.0;
        let mut initialized = false;
        let mut uncut = true;
        for n in 0..12 {
            let mid = nth_vertex(y, n);
            if mid[0] < 0.0 {
                continue;
            }
            let mid_hue = hue_of(mid);
            if !initialized {
                left = mid;
                right = mid;
                left_hue = mid_hue;
                right_hue = mid_hue;
                initialized = true;
                continue;
            }
            if uncut || are_in_cyclic_order(left_hue, mid_hue, right_hue) {
                uncut = false;
                if are_in_cyclic_order(left_hue, target_hue, mid_hue) {
                    right = mid;
                    right_hue = mid_hue;
                } else {
                    left = mid;
                    left_hue = mid_hue;
                }
            }
        }
        [left, right]
    }

    pub fn midpoint(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [
            (a[0] + b[0]) / 2.0,
            (a[1] + b[1]) / 2.0,
            (a[2] + b[2]) / 2.0,
        ]
    }

    pub fn critical_plane_below(x: f64) -> i32 {
        (x - 0.5).floor() as i32
    }

    pub fn critical_plane_above(x: f64) -> i32 {
        (x - 0.5).ceil() as i32
    }

    /// Finds a color with the given Y and hue on the boundary of the cube.
    ///
    /// Returns the desired color, in linear RGB coordinates.
    pub fn bisect_to_limit(y: f64, target_hue: f64) -> [f64; 3] {
        let segment = bisect_to_segment(y, target_hue);
        let mut left = segment[0];
        let mut left_hue = hue_of(left);
        let mut right = segment[1];
        for axis in 0..3 {
            if left[axis] != right[axis] {
                let mut l_plane: i32;
                let mut r_plane: i32;
                if left[axis] < right[axis] {
                    l_plane = critical_plane_below(true_delinearized(left[axis]));
                    r_plane = critical_plane_above(true_delinearized(right[axis]));
                } else {
                    l_plane = critical_plane_above(true_delinearized(left[axis]));
                    r_plane = critical_plane_below(true_delinearized(right[axis]));
                }
                for _ in 0..8 {
                    if (r_plane - l_plane).abs() <= 1 {
                        break;
                    }
                    // Java: (int) Math.floor((lPlane + rPlane) / 2.0) — the
                    // int addition happens before the double division.
                    let plane_sum = (l_plane + r_plane) as f64;
                    let m_plane = (plane_sum / 2.0).floor() as i32;
                    let mid_plane_coordinate = CRITICAL_PLANES[m_plane as usize];
                    let mid = set_coordinate(left, mid_plane_coordinate, right, axis);
                    let mid_hue = hue_of(mid);
                    if are_in_cyclic_order(left_hue, target_hue, mid_hue) {
                        right = mid;
                        r_plane = m_plane;
                    } else {
                        left = mid;
                        left_hue = mid_hue;
                        l_plane = m_plane;
                    }
                }
            }
        }
        midpoint(left, right)
    }

    pub fn inverse_chromatic_adaptation(adapted: f64) -> f64 {
        let adapted_abs = adapted.abs();
        let base = java_max(0.0, 27.13 * adapted_abs / (400.0 - adapted_abs));
        f64::from(MathUtils::signum(adapted)) * base.powf(1.0 / 0.42)
    }

    /// Finds a color with the given hue, chroma, and Y.
    ///
    /// Returns the desired color as an ARGB integer if found; 0 otherwise
    /// (0 is a safe sentinel: [`ColorUtils::argb_from_linrgb`] always sets
    /// the alpha channel to 0xFF, so a real result is never 0).
    pub fn find_result_by_j(hue_radians: f64, chroma: f64, y: f64) -> u32 {
        // Initial estimate of j.
        let mut j = y.sqrt() * 11.0;
        // ===========================================================
        // Operations inlined from Cam16 to avoid repeated calculation
        // ===========================================================
        let vc = default_vc();
        let t_inner_coeff = 1.0 / (1.64 - 0.29f64.powf(vc.n)).powf(0.73);
        let e_hue = 0.25 * ((hue_radians + 2.0).cos() + 3.8);
        let p1 = e_hue * (50000.0 / 13.0) * vc.nc * vc.ncb;
        let h_sin = hue_radians.sin();
        let h_cos = hue_radians.cos();
        for iteration_round in 0..5 {
            // ===========================================================
            // Operations inlined from Cam16 to avoid repeated calculation
            // ===========================================================
            let j_normalized = j / 100.0;
            let alpha = if chroma == 0.0 || j == 0.0 {
                0.0
            } else {
                chroma / j_normalized.sqrt()
            };
            let t = (alpha * t_inner_coeff).powf(1.0 / 0.9);
            let ac = vc.aw * j_normalized.powf(1.0 / vc.c / vc.z);
            let p2 = ac / vc.nbb;
            let gamma =
                23.0 * (p2 + 0.305) * t / (23.0 * p1 + 11.0 * t * h_cos + 108.0 * t * h_sin);
            let a = gamma * h_cos;
            let b = gamma * h_sin;
            let r_a = (460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0;
            let g_a = (460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0;
            let b_a = (460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0;
            let r_c_scaled = inverse_chromatic_adaptation(r_a);
            let g_c_scaled = inverse_chromatic_adaptation(g_a);
            let b_c_scaled = inverse_chromatic_adaptation(b_a);
            let linrgb = MathUtils::matrix_multiply(
                [r_c_scaled, g_c_scaled, b_c_scaled],
                LINRGB_FROM_SCALED_DISCOUNT,
            );
            // ===========================================================
            // Operations inlined from Cam16 to avoid repeated calculation
            // ===========================================================
            if linrgb[0] < 0.0 || linrgb[1] < 0.0 || linrgb[2] < 0.0 {
                return 0;
            }
            let k_r = Y_FROM_LINRGB[0];
            let k_g = Y_FROM_LINRGB[1];
            let k_b = Y_FROM_LINRGB[2];
            let fnj = k_r * linrgb[0] + k_g * linrgb[1] + k_b * linrgb[2];
            if fnj <= 0.0 {
                return 0;
            }
            if iteration_round == 4 || (fnj - y).abs() < 0.002 {
                if linrgb[0] > 100.01 || linrgb[1] > 100.01 || linrgb[2] > 100.01 {
                    return 0;
                }
                return ColorUtils::argb_from_linrgb(linrgb);
            }
            // Iterates with Newton's method, using 2 * fn(j) / j as the
            // approximation of fn'(j).
            j -= (fnj - y) * j / (2.0 * fnj);
        }
        0
    }
}

/// A class that solves the HCT equation. Ported from `hct/HctSolver.java`
/// (auto-generated upstream; the bisection/Newton search logic is ported
/// exactly).
pub struct HctSolver;

impl HctSolver {
    /// Finds an sRGB color with the given hue, chroma, and L*, if possible.
    ///
    /// The returned color has sufficiently close hue, chroma, and L* to the
    /// desired values if possible; otherwise the hue and L* will be
    /// sufficiently close and chroma will be maximized (gamut mapping onto
    /// the sRGB cube boundary).
    ///
    /// Out-of-range inputs are corrected exactly like the Java original:
    /// chroma < 0.0001, L* < 0.0001, or L* > 99.9999 fall back to a grayscale
    /// color of that L* (clamped into the sRGB cube); hues are sanitized into
    /// [0, 360). NaN and infinite inputs never panic and produce the same
    /// result as the Java reference implementation (verified by tests).
    // Keep the Java original's guard form: `!(0.0001..=99.9999).contains(..)`
    // would be true for NaN and take the grayscale fallback, while Java's
    // comparisons are false for NaN and let the solver run (producing
    // 0xFF000000, verified against the reference).
    #[allow(clippy::manual_range_contains)]
    pub fn solve_to_int(hue_degrees: f64, chroma: f64, lstar: f64) -> u32 {
        if chroma < 0.0001 || lstar < 0.0001 || lstar > 99.9999 {
            return ColorUtils::argb_from_lstar(lstar);
        }
        let hue_degrees = MathUtils::sanitize_degrees_double(hue_degrees);
        let hue_radians = hue_degrees / 180.0 * PI;
        let y = ColorUtils::y_from_lstar(lstar);
        let exact_answer = solver::find_result_by_j(hue_radians, chroma, y);
        if exact_answer != 0 {
            return exact_answer;
        }
        let linrgb = solver::bisect_to_limit(y, hue_radians);
        ColorUtils::argb_from_linrgb(linrgb)
    }

    /// Finds a CAM16 object representing the sRGB color with the given hue,
    /// chroma, and L* (see [`HctSolver::solve_to_int`]).
    pub fn solve_to_cam(hue_degrees: f64, chroma: f64, lstar: f64) -> Cam16 {
        Cam16::from_int(Self::solve_to_int(hue_degrees, chroma, lstar))
    }
}

/// HCT, hue, chroma, and tone. A color system that provides a perceptually
/// accurate color measurement system that can also accurately render what
/// colors will appear as in different lighting environments.
///
/// Using L* (tone) creates a link between the color system, contrast, and
/// thus accessibility: a difference of 40 in HCT tone guarantees a contrast
/// ratio >= 3.0, and a difference of 50 guarantees a contrast ratio >= 4.5.
///
/// Ported from `hct/Hct.java`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hct {
    hue: f64,
    chroma: f64,
    tone: f64,
    argb: u32,
}

impl Hct {
    /// Create an HCT color from hue, chroma, and tone.
    ///
    /// * `hue`: 0 <= hue < 360; invalid values are corrected.
    /// * `chroma`: informally, colorfulness. The color returned may be lower
    ///   than the requested chroma; chroma has a different maximum for any
    ///   given hue and tone (gamut mapping, see [`HctSolver::solve_to_int`]).
    /// * `tone`: 0 <= tone <= 100; invalid values are corrected.
    ///
    /// Returns the HCT representation of a color in default viewing
    /// conditions. Note that, like the Java original, the stored
    /// hue/chroma/tone are re-derived from the solved ARGB color and may
    /// differ from the requested values.
    pub fn from(hue: f64, chroma: f64, tone: f64) -> Hct {
        let argb = HctSolver::solve_to_int(hue, chroma, tone);
        Hct::from_int(argb)
    }

    /// Create an HCT color from a color.
    ///
    /// * `argb`: ARGB representation of a color. Like the Java original, the
    ///   ARGB value (including its alpha channel) is stored as-is; the
    ///   hue/chroma/tone are derived from the RGB channels.
    pub fn from_int(argb: u32) -> Hct {
        let mut hct = Hct {
            hue: 0.0,
            chroma: 0.0,
            tone: 0.0,
            argb: 0,
        };
        hct.set_internal_state(argb);
        hct
    }

    /// Hue of this color.
    pub fn hue(&self) -> f64 {
        self.hue
    }

    /// Chroma of this color.
    pub fn chroma(&self) -> f64 {
        self.chroma
    }

    /// Tone (L*) of this color.
    pub fn tone(&self) -> f64 {
        self.tone
    }

    /// ARGB representation of this color (as stored by [`Hct::from_int`] or
    /// solved by [`Hct::from`]).
    pub fn to_int(&self) -> u32 {
        self.argb
    }

    /// Set the hue of this color. Chroma may decrease because chroma has a
    /// different maximum for any given hue and tone.
    ///
    /// * `new_hue`: 0 <= new_hue < 360; invalid values are corrected.
    pub fn set_hue(&mut self, new_hue: f64) {
        self.set_internal_state(HctSolver::solve_to_int(new_hue, self.chroma, self.tone));
    }

    /// Set the chroma of this color. Chroma may decrease because chroma has a
    /// different maximum for any given hue and tone.
    pub fn set_chroma(&mut self, new_chroma: f64) {
        self.set_internal_state(HctSolver::solve_to_int(self.hue, new_chroma, self.tone));
    }

    /// Set the tone of this color. Chroma may decrease because chroma has a
    /// different maximum for any given hue and tone.
    ///
    /// * `new_tone`: 0 <= new_tone <= 100; invalid values are corrected.
    pub fn set_tone(&mut self, new_tone: f64) {
        self.set_internal_state(HctSolver::solve_to_int(self.hue, self.chroma, new_tone));
    }

    /// Whether the hue is in the blue range [250, 270).
    pub fn is_blue(hue: f64) -> bool {
        (250.0..270.0).contains(&hue)
    }

    /// Whether the hue is in the yellow range [105, 125).
    pub fn is_yellow(hue: f64) -> bool {
        (105.0..125.0).contains(&hue)
    }

    /// Whether the hue is in the cyan range [170, 207).
    pub fn is_cyan(hue: f64) -> bool {
        (170.0..207.0).contains(&hue)
    }

    /// Translate a color into different viewing conditions.
    ///
    /// Colors change appearance: the same color, as in hex code, on white
    /// looks different than on black (color relativity, most famously
    /// explicated by Josef Albers in "Interaction of Color"). HCT is based on
    /// CAM16, a color appearance model, and uses it to make these
    /// calculations. See [`ViewingConditions::make`] for parameters affecting
    /// color appearance.
    pub fn in_viewing_conditions(&self, vc: &ViewingConditions) -> Hct {
        // 1. Use CAM16 to find XYZ coordinates of color in specified VC.
        let cam16 = Cam16::from_int(self.to_int());
        let viewed_in_vc = cam16.xyz_in_viewing_conditions(vc);

        // 2. Create CAM16 of those XYZ coordinates in default VC.
        let recast_in_vc = Cam16::from_xyz_in_viewing_conditions(
            viewed_in_vc[0],
            viewed_in_vc[1],
            viewed_in_vc[2],
            default_vc(),
        );

        // 3. Create HCT from:
        // - CAM16 using default VC with XYZ coordinates in specified VC.
        // - L* converted from Y in XYZ coordinates in specified VC.
        Hct::from(
            recast_in_vc.hue(),
            recast_in_vc.chroma(),
            ColorUtils::lstar_from_y(viewed_in_vc[1]),
        )
    }

    fn set_internal_state(&mut self, argb: u32) {
        self.argb = argb;
        let cam = Cam16::from_int(argb);
        self.hue = cam.hue();
        self.chroma = cam.chroma();
        self.tone = ColorUtils::lstar_from_argb(argb);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// Absolute tolerance for full-precision golden values dumped from the
    /// Java reference implementation at revision bd811e4. Matches the 1e-7
    /// accuracy of the upstream Swift `Cam16Tests`; ULP-level libm
    /// differences between HotSpot's fdlibm and the system libm are orders
    /// of magnitude smaller.
    const TOL: f64 = 1e-7;

    #[track_caller]
    fn assert_close(actual: f64, expected: f64, tol: f64, what: &str) {
        assert!(
            (actual - expected).abs() <= tol,
            "{what}: expected {expected:.17e}, got {actual:.17e} (tol {tol:.1e})"
        );
    }

    /// Asserts all nine CAM16 dimensions against a golden vector in the order
    /// [hue, chroma, j, q, m, s, jstar, astar, bstar].
    #[track_caller]
    fn assert_cam(cam: &Cam16, expected: [f64; 9], what: &str) {
        let actual = [
            cam.hue(),
            cam.chroma(),
            cam.j(),
            cam.q(),
            cam.m(),
            cam.s(),
            cam.jstar(),
            cam.astar(),
            cam.bstar(),
        ];
        let names = [
            "hue", "chroma", "j", "q", "m", "s", "jstar", "astar", "bstar",
        ];
        for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
            assert_close(*a, *e, TOL, &format!("{what}.{}", names[i]));
        }
    }

    /// Asserts all twelve viewing-condition values against a golden vector in
    /// the order [n, aw, nbb, ncb, c, nc, rgbD0, rgbD1, rgbD2, fl, flRoot, z].
    #[track_caller]
    fn assert_vc(vc: &ViewingConditions, expected: [f64; 12], what: &str) {
        let actual = [
            vc.n(),
            vc.aw(),
            vc.nbb(),
            vc.ncb(),
            vc.c(),
            vc.nc(),
            vc.rgb_d()[0],
            vc.rgb_d()[1],
            vc.rgb_d()[2],
            vc.fl(),
            vc.fl_root(),
            vc.z(),
        ];
        let names = [
            "n", "aw", "nbb", "ncb", "c", "nc", "rgbD0", "rgbD1", "rgbD2", "fl", "flRoot", "z",
        ];
        for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
            assert_close(*a, *e, TOL, &format!("{what}.{}", names[i]));
        }
    }

    fn color_is_on_boundary(argb: u32) -> bool {
        let r = ColorUtils::red_from_argb(argb);
        let g = ColorUtils::green_from_argb(argb);
        let b = ColorUtils::blue_from_argb(argb);
        r == 0 || r == 255 || g == 0 || g == 255 || b == 0 || b == 255
    }

    // ------------------------------------------------------------------
    // MathUtils (goldens: swift .../UtilsTests/MathUtilsTests.swift)
    // ------------------------------------------------------------------

    #[test]
    fn math_utils_golden() {
        assert_eq!(MathUtils::signum(-2.0), -1);
        assert_eq!(MathUtils::signum(0.0), 0);
        assert_eq!(MathUtils::signum(2.0), 1);

        assert_eq!(MathUtils::lerp(0.0, 1.0, 0.5), 0.5);
        assert_eq!(MathUtils::lerp(0.0, 1.0, 0.2), 0.2);
        assert_eq!(MathUtils::lerp(0.0, 1.0, 0.8), 0.8);
        assert_eq!(MathUtils::lerp(0.0, 100.0, 0.5), 50.0);

        assert_eq!(MathUtils::clamp_int(0, 2, -1), 0);
        assert_eq!(MathUtils::clamp_int(0, 2, 1), 1);
        assert_eq!(MathUtils::clamp_int(0, 2, 3), 2);

        assert_eq!(MathUtils::clamp_double(0.0, 2.0, -1.0), 0.0);
        assert_eq!(MathUtils::clamp_double(0.0, 2.0, 1.0), 1.0);
        assert_eq!(MathUtils::clamp_double(0.0, 2.0, 3.0), 2.0);

        assert_eq!(MathUtils::sanitize_degrees_int(20), 20);
        assert_eq!(MathUtils::sanitize_degrees_int(360), 0);
        assert_eq!(MathUtils::sanitize_degrees_int(420), 60);

        assert_eq!(MathUtils::sanitize_degrees_double(20.0), 20.0);
        assert_eq!(MathUtils::sanitize_degrees_double(360.0), 0.0);
        assert_eq!(MathUtils::sanitize_degrees_double(420.0), 60.0);

        // Exact values from MathUtilsTests.swift (only +,-,abs involved, so
        // bit-exact across IEEE implementations).
        let cases = [
            (274.6219605304299, 77.72547409861208, 163.10351356818222),
            (34.300891775453685, 345.71661212068005, 48.58427965477364),
            (133.40137028102632, 242.91571888782715, 109.51434860680084),
            (190.0917641906071, 212.50303144714914, 22.411267256542033),
            (74.32650812140363, 8.216795031646305, 66.10971308975734),
            (297.86357401167163, 40.68646508824719, 102.82289107657556),
            (267.81615364209966, 278.2059089562928, 10.38975531419311),
            (174.5904980548994, 23.563620558167703, 151.0268774967317),
            (157.88312470562747, 136.9620280065816, 20.921096699045876),
            (125.57678704737181, 232.55663167025088, 106.97984462287907),
            (29.516420072682976, 282.618422595264, 106.89799747741898),
        ];
        for (a, b, expected) in cases {
            assert_eq!(MathUtils::difference_degrees(a, b), expected);
        }

        assert_eq!(
            MathUtils::matrix_multiply(
                [0.0, 1.0, 2.0],
                [[1.0, 2.0, 3.0], [2.0, 3.0, 4.0], [4.0, 5.0, 6.0]]
            ),
            [8.0, 11.0, 17.0]
        );
        assert_eq!(
            MathUtils::matrix_multiply(
                [3.0, 4.0, 5.0],
                [[3.0, 7.0, 1.0], [5.0, 8.0, 2.0], [6.0, 9.0, 3.0]]
            ),
            [42.0, 57.0, 69.0]
        );
    }

    /// Port of MathUtilsTests.swift testRotationDirection: compares against
    /// the original (pre-sanitize) implementation over a grid of angles.
    #[test]
    fn math_utils_rotation_direction_matches_original() {
        fn original_rotation_direction(from: f64, to: f64) -> f64 {
            let a = to - from;
            let b = to - from + 360.0;
            let c = to - from - 360.0;
            let a_abs = a.abs();
            let b_abs = b.abs();
            let c_abs = c.abs();
            if a_abs <= b_abs && a_abs <= c_abs {
                if a >= 0.0 {
                    1.0
                } else {
                    -1.0
                }
            } else if b_abs <= a_abs && b_abs <= c_abs {
                if b >= 0.0 {
                    1.0
                } else {
                    -1.0
                }
            } else if c >= 0.0 {
                1.0
            } else {
                -1.0
            }
        }

        let mut from = 0.0;
        while from < 360.0 {
            let mut to = 7.5;
            while to < 360.0 {
                let expected = original_rotation_direction(from, to);
                let actual = MathUtils::rotation_direction(from, to);
                assert_eq!(actual, expected, "from={from} to={to}");
                assert_eq!(actual.abs(), 1.0);
                to += 15.0;
            }
            from += 15.0;
        }
    }

    // ------------------------------------------------------------------
    // ColorUtils (goldens: swift .../UtilsTests/ColorUtilsTests.swift,
    // typescript/utils/utils_test.ts, Java reference dumps)
    // ------------------------------------------------------------------

    #[test]
    fn color_utils_argb_golden() {
        // ColorUtilsTests.swift / utils_test.ts.
        assert_eq!(ColorUtils::argb_from_rgb(0, 0, 0), 0xFF00_0000);
        assert_eq!(ColorUtils::argb_from_rgb(255, 255, 255), 0xFFFF_FFFF);
        assert_eq!(ColorUtils::argb_from_rgb(50, 150, 250), 0xFF32_96FA);

        let argb = 0xFF32_96FA;
        assert_eq!(ColorUtils::alpha_from_argb(argb), 0xFF);
        assert_eq!(ColorUtils::red_from_argb(argb), 0x32);
        assert_eq!(ColorUtils::green_from_argb(argb), 0x96);
        assert_eq!(ColorUtils::blue_from_argb(argb), 0xFA);
        assert!(ColorUtils::is_opaque(argb));
        assert!(!ColorUtils::is_opaque(0x0032_96FA));
    }

    #[test]
    fn color_utils_y_from_lstar_golden() {
        // utils_test.ts / ColorUtilsTests.swift (accuracy 1e-5).
        let cases = [
            (0.0, 0.0),
            (0.1, 0.0110705),
            (0.2, 0.0221411),
            (0.3, 0.0332116),
            (0.4, 0.0442822),
            (0.5, 0.0553528),
            (1.0, 0.1107056),
            (2.0, 0.2214112),
            (3.0, 0.3321169),
            (4.0, 0.4428225),
            (5.0, 0.5535282),
            (8.0, 0.8856451),
            (10.0, 1.1260199),
            (15.0, 1.9085832),
            (20.0, 2.9890524),
            (25.0, 4.4154767),
            (30.0, 6.2359055),
            (40.0, 11.2509737),
            (50.0, 18.4186518),
            (60.0, 28.1233342),
            (70.0, 40.7494157),
            (80.0, 56.6812907),
            (90.0, 76.3033539),
            (95.0, 87.6183294),
            (99.0, 97.4360239),
            (100.0, 100.0),
        ];
        for (lstar, expected) in cases {
            assert_close(
                ColorUtils::y_from_lstar(lstar),
                expected,
                1e-5,
                &format!("yFromLstar({lstar})"),
            );
        }
        // Full-precision Java reference dump.
        assert_close(
            ColorUtils::y_from_lstar(50.0),
            18.418651851244416,
            TOL,
            "yFromLstar(50) java dump",
        );
    }

    #[test]
    fn color_utils_lstar_from_y_golden() {
        let cases = [
            (0.0, 0.0),
            (0.1, 0.9032962),
            (0.2, 1.8065925),
            (0.3, 2.7098888),
            (0.4, 3.6131851),
            (0.5, 4.5164814),
            (0.8856451, 8.0),
            (1.0, 8.9914424),
            (2.0, 15.4872443),
            (3.0, 20.0438970),
            (4.0, 23.6714419),
            (5.0, 26.7347653),
            (10.0, 37.8424304),
            (15.0, 45.6341970),
            (20.0, 51.8372115),
            (25.0, 57.0754208),
            (30.0, 61.6542222),
            (40.0, 69.4695307),
            (50.0, 76.0692610),
            (60.0, 81.8381891),
            (70.0, 86.9968642),
            (80.0, 91.6848609),
            (90.0, 95.9967686),
            (95.0, 98.0335184),
            (99.0, 99.6120372),
            (100.0, 100.0),
        ];
        for (y, expected) in cases {
            assert_close(
                ColorUtils::lstar_from_y(y),
                expected,
                1e-5,
                &format!("lstarFromY({y})"),
            );
        }
    }

    /// Port of utils_test.ts "is inverse of" loops (tolerance 1e-8).
    #[test]
    fn color_utils_y_lstar_are_inverse() {
        for i in 0..=1000 {
            let y = i as f64 / 10.0;
            let reconstructed = ColorUtils::y_from_lstar(ColorUtils::lstar_from_y(y));
            assert_close(reconstructed, y, 1e-8, &format!("y roundtrip at {y}"));
        }
        for i in 0..=1000 {
            let lstar = i as f64 / 10.0;
            let reconstructed = ColorUtils::lstar_from_y(ColorUtils::y_from_lstar(lstar));
            assert_close(
                reconstructed,
                lstar,
                1e-8,
                &format!("lstar roundtrip at {lstar}"),
            );
        }
    }

    #[test]
    fn color_utils_spot_golden_java_dump() {
        // Full-precision dumps of the Java reference at bd811e4.
        assert_close(
            ColorUtils::lstar_from_argb(0xFFFF_0000),
            53.232881785842450,
            TOL,
            "lstarFromArgb(red)",
        );
        assert_eq!(ColorUtils::argb_from_lstar(50.0), 0xFF77_7777);
        assert_close(
            ColorUtils::linearized(128),
            21.586050011389926,
            TOL,
            "linearized(128)",
        );
        assert_eq!(ColorUtils::delinearized(50.0), 0xBC);
        let xyz = ColorUtils::xyz_from_argb(0xFFFF_0000);
        assert_close(xyz[0], 41.233895000000000, TOL, "xyzFromArgb(red).x");
        assert_close(xyz[1], 21.260000000000000, TOL, "xyzFromArgb(red).y");
        assert_close(xyz[2], 1.9321410000000000, TOL, "xyzFromArgb(red).z");
        assert_eq!(
            ColorUtils::argb_from_xyz(xyz[0], xyz[1], xyz[2]),
            0xFFFF_0000,
            "argbFromXyz(xyzFromArgb(red))"
        );
        // luminance (addition of this port): Y of the color.
        assert_close(
            ColorUtils::luminance(0xFFFF_0000),
            21.26,
            TOL,
            "luminance(red)",
        );
        assert_eq!(ColorUtils::luminance(0xFF00_0000), 0.0);
        assert_close(
            ColorUtils::luminance(0xFFFF_FFFF),
            100.0,
            TOL,
            "luminance(white)",
        );
        assert_eq!(ColorUtils::white_point_d65(), [95.047, 100.0, 108.883]);
    }

    /// Port of ColorUtilsTests.swift testLinearizeDelinearize and
    /// testRgbToLstarToRgb (exact equality over all 256 channel values).
    #[test]
    fn color_utils_channel_roundtrips() {
        for component in 0..=255u32 {
            assert_eq!(
                ColorUtils::delinearized(ColorUtils::linearized(component)),
                component as i32,
                "linearize/delinearize roundtrip at {component}"
            );
            let argb =
                ColorUtils::argb_from_rgb(component as i32, component as i32, component as i32);
            assert_eq!(
                ColorUtils::argb_from_lstar(ColorUtils::lstar_from_argb(argb)),
                argb,
                "gray lstar roundtrip at {component}"
            );
        }
    }

    /// Port of ColorUtilsTests.swift testRgbToXyzToRgb / testRgbToLabToRgb /
    /// testRgbToLstarToYCommutes over the 8-step RGB range
    /// [0, 36, 73, 109, 146, 182, 219, 255] (createRange(0, 255, 8) rounded).
    #[test]
    fn color_utils_rgb_space_roundtrips() {
        let range = [0, 36, 73, 109, 146, 182, 219, 255];
        for r in range {
            for g in range {
                for b in range {
                    let argb = ColorUtils::argb_from_rgb(r, g, b);

                    let xyz = ColorUtils::xyz_from_argb(argb);
                    let converted = ColorUtils::argb_from_xyz(xyz[0], xyz[1], xyz[2]);
                    assert!(
                        ((ColorUtils::red_from_argb(converted) as i32 - r) as f64).abs() <= 1.5
                            && ((ColorUtils::green_from_argb(converted) as i32 - g) as f64).abs()
                                <= 1.5
                            && ((ColorUtils::blue_from_argb(converted) as i32 - b) as f64).abs()
                                <= 1.5,
                        "rgb->xyz->rgb drift at ({r}, {g}, {b})"
                    );

                    let lab = ColorUtils::lab_from_argb(argb);
                    let converted = ColorUtils::argb_from_lab(lab[0], lab[1], lab[2]);
                    assert!(
                        ((ColorUtils::red_from_argb(converted) as i32 - r) as f64).abs() <= 1.5
                            && ((ColorUtils::green_from_argb(converted) as i32 - g) as f64).abs()
                                <= 1.5
                            && ((ColorUtils::blue_from_argb(converted) as i32 - b) as f64).abs()
                                <= 1.5,
                        "rgb->lab->rgb drift at ({r}, {g}, {b})"
                    );

                    let y = ColorUtils::y_from_lstar(ColorUtils::lstar_from_argb(argb));
                    let y2 = ColorUtils::xyz_from_argb(argb)[1];
                    assert_close(y, y2, 1e-5, &format!("lstar/y commute at ({r}, {g}, {b})"));
                }
            }
        }
    }

    /// Port of ColorUtilsTests.swift testLstarToRgbToYCommutes.
    #[test]
    fn color_utils_lstar_to_rgb_to_y_commutes() {
        // createRange(0, 100, 1001): step = 100/1000, value = step * index.
        let step = 100.0 / 1000.0;
        for index in 0..1001 {
            let lstar = step * index as f64;
            let argb = ColorUtils::argb_from_lstar(lstar);
            let y = ColorUtils::xyz_from_argb(argb)[1];
            let y2 = ColorUtils::y_from_lstar(lstar);
            assert_close(y, y2, 1.0, &format!("lstar->rgb->y at {lstar}"));
        }
    }

    // ------------------------------------------------------------------
    // Contrast (goldens: Java reference dumps at bd811e4; the TypeScript
    // contrast_test.ts values differ because the TS port clamps tones in
    // ratioOfTones while the pinned Java revision does not)
    // ------------------------------------------------------------------

    #[test]
    fn contrast_golden() {
        assert_eq!(Contrast::RATIO_MIN, 1.0);
        assert_eq!(Contrast::RATIO_MAX, 21.0);
        assert_eq!(Contrast::RATIO_30, 3.0);
        assert_eq!(Contrast::RATIO_45, 4.5);
        assert_eq!(Contrast::RATIO_70, 7.0);

        assert_eq!(Contrast::ratio_of_ys(0.0, 100.0), 21.0);
        assert_close(
            Contrast::ratio_of_tones(-10.0, 110.0),
            34.204355152983310,
            TOL,
            "ratioOfTones(-10, 110) — Java does not clamp",
        );
        assert_close(
            Contrast::ratio_of_tones(0.0, 100.0),
            21.0,
            TOL,
            "ratioOfTones(0, 100)",
        );
        assert_close(
            Contrast::ratio_of_tones(50.0, 90.0),
            3.4717350293045260,
            TOL,
            "ratioOfTones(50, 90)",
        );

        assert_eq!(Contrast::lighter(90.0, 10.0), -1.0);
        assert_eq!(Contrast::lighter(110.0, 2.0), -1.0);
        assert_eq!(Contrast::lighter(-10.0, 2.0), -1.0);
        assert_eq!(Contrast::lighter_unsafe(100.0, 2.0), 100.0);
        assert_close(
            Contrast::lighter(20.0, 3.0),
            51.048759634948330,
            TOL,
            "lighter(20, 3)",
        );
        assert_eq!(Contrast::lighter(60.0, 4.5), -1.0);

        assert_eq!(Contrast::darker(10.0, 20.0), -1.0);
        assert_eq!(Contrast::darker(110.0, 2.0), -1.0);
        assert_eq!(Contrast::darker(-10.0, 2.0), -1.0);
        assert_eq!(Contrast::darker_unsafe(0.0, 2.0), 0.0);
        assert_close(
            Contrast::darker(80.0, 3.0),
            45.992423654625130,
            TOL,
            "darker(80, 3)",
        );
        assert_eq!(Contrast::darker(40.0, 4.5), -1.0);
    }

    // ------------------------------------------------------------------
    // ViewingConditions (goldens: typescript/hct/hct_test.ts "viewing
    // conditions" block; Kotlin ViewingConditionsTest.kt scenarios with
    // full-precision Java reference dumps)
    // ------------------------------------------------------------------

    #[test]
    fn viewing_conditions_default_golden() {
        let vc = ViewingConditions::default();
        // typescript/hct/hct_test.ts (toBeCloseTo(x, 3) => tol 5e-4).
        assert_close(vc.n(), 0.184, 5e-4, "default.n (ts)");
        assert_close(vc.aw(), 29.981, 5e-4, "default.aw (ts)");
        assert_close(vc.nbb(), 1.017, 5e-4, "default.nbb (ts)");
        assert_close(vc.ncb(), 1.017, 5e-4, "default.ncb (ts)");
        assert_close(vc.c(), 0.69, 5e-4, "default.c (ts)");
        assert_close(vc.nc(), 1.0, 5e-4, "default.nc (ts)");
        assert_close(vc.rgb_d()[0], 1.021, 5e-4, "default.rgbD0 (ts)");
        assert_close(vc.rgb_d()[1], 0.986, 5e-4, "default.rgbD1 (ts)");
        assert_close(vc.rgb_d()[2], 0.934, 5e-4, "default.rgbD2 (ts)");
        assert_close(vc.fl(), 0.388, 5e-4, "default.fl (ts)");
        assert_close(vc.fl_root(), 0.789, 5e-4, "default.flRoot (ts)");
        assert_close(vc.z(), 1.909, 5e-4, "default.z (ts)");

        // Full-precision Java reference dump of ViewingConditions.DEFAULT.
        assert_vc(
            &vc,
            [
                0.18418651851244416,
                29.980997194447333,
                1.0169191804458755,
                1.0169191804458755,
                0.69,
                1.0,
                1.0211777027575200,
                0.98630772942801240,
                0.93396050828022990,
                0.38848145378003530,
                0.78948261793049370,
                1.9091695684836520,
            ],
            "default (java dump)",
        );

        // Default trait == defaultWithBackgroundLstar(50.0).
        assert_eq!(
            ViewingConditions::default(),
            ViewingConditions::default_with_background_lstar(50.0)
        );
    }

    /// Port of the Kotlin ViewingConditionsTest.kt scenarios; expected values
    /// are full-precision dumps of the Java reference for exactly those
    /// inputs (the Kotlin test itself compares two implementations and
    /// contains no literals).
    #[test]
    fn viewing_conditions_make_golden() {
        let white_point = [0.95047, 1.0, 1.08883];

        // testMake
        let vc = ViewingConditions::make(white_point, 11.72, 50.0, 2.0, false);
        assert_vc(
            &vc,
            [
                18.418651851244416,
                11.153493606961575,
                0.40484281760888885,
                0.40484281760888885,
                0.69,
                1.0,
                86.780673442158960,
                83.293715559150710,
                78.059052667098210,
                0.38841873995259270,
                0.78945075381332030,
                5.7716956848365210,
            ],
            "make(default)",
        );

        // testMakeDiscountingLuminance
        let vc = ViewingConditions::make(white_point, 11.72, 50.0, 2.0, true);
        assert_vc(
            &vc,
            [
                18.418651851244416,
                11.941888086613009,
                0.40484281760888885,
                0.40484281760888885,
                0.69,
                1.0,
                102.50597119338926,
                98.379784813378400,
                92.185504453874470,
                0.38841873995259270,
                0.78945075381332030,
                5.7716956848365210,
            ],
            "make(discounting)",
        );

        // testMakeDiscountingSurround (surround = -5.0)
        let vc = ViewingConditions::make(white_point, 11.72, 50.0, -5.0, false);
        assert_vc(
            &vc,
            [
                18.418651851244416,
                6.8636936611413540,
                0.40484281760888885,
                0.40484281760888885,
                0.20000000000000062,
                0.30000000000000004,
                26.734202032647687,
                25.688114667745218,
                24.117715800129467,
                0.38841873995259270,
                0.78945075381332030,
                5.7716956848365210,
            ],
            "make(surround -5)",
        );

        // testDefaultWithBackgroundLstar (lstar = 60.0)
        let vc = ViewingConditions::default_with_background_lstar(60.0);
        assert_vc(
            &vc,
            [
                0.28123334290048790,
                27.547632442503403,
                0.93438238978398900,
                0.93438238978398900,
                0.69,
                1.0,
                1.0211777027575200,
                0.98630772942801240,
                0.93396050828022990,
                0.38848145378003530,
                0.78948261793049370,
                2.0103143811933520,
            ],
            "defaultWithBackgroundLstar(60)",
        );
    }

    // ------------------------------------------------------------------
    // Cam16 (goldens: swift .../HctTests/Cam16Tests.swift cross-checked
    // against full-precision Java reference dumps; Kotlin Cam16Test.kt
    // scenarios with Java reference dumps; typescript/hct/hct_test.ts)
    // ------------------------------------------------------------------

    /// Port of Cam16Tests.swift testCam16: ten colors x nine dimensions.
    /// Expected values are the full-precision Java reference dumps (which
    /// match the Swift test's 1e-7-accuracy literals to ~1e-13).
    #[test]
    fn cam16_swift_golden() {
        let cases: [(u32, [f64; 9]); 10] = [
            (
                1_151_024_110,
                [
                    311.42806917590127,
                    81.194227776982190,
                    39.809576370253260,
                    98.125836174605740,
                    64.101431506216710,
                    80.824342217701630,
                    52.927210914635715,
                    26.141440252597192,
                    -29.622376253821233,
                ],
            ),
            (
                2_599_766_946,
                [
                    355.05034616786040,
                    81.362072282923490,
                    52.568666233905670,
                    112.75948188554011,
                    64.233941826172500,
                    75.475456974887400,
                    65.327482305211390,
                    39.413992608446186,
                    -3.4133817911641690,
                ],
            ),
            (
                207_007_830,
                [
                    145.62456894249067,
                    57.859981630566900,
                    53.542702056825256,
                    113.79933774011005,
                    45.679449771110230,
                    63.356410592298550,
                    66.207932333489600,
                    -25.835104328308310,
                    17.673397686621747,
                ],
            ),
            (
                2_178_068_049,
                [
                    89.182189541988170,
                    39.295556660025774,
                    64.648648060890510,
                    125.04585955071940,
                    31.023158944993195,
                    49.809060584658496,
                    75.662399050090270,
                    0.33487062685610275,
                    23.459434168258763,
                ],
            ),
            (
                2_293_293_753,
                [
                    154.90292039856695,
                    30.417635652666302,
                    79.409548266750200,
                    138.58810463022755,
                    24.014194626322910,
                    41.626609165340580,
                    86.765929299274260,
                    -17.343486416766368,
                    8.1232047388486970,
                ],
            ),
            (
                2_127_352_735,
                [
                    119.29861501791848,
                    23.670893190788080,
                    76.653798343264000,
                    136.16216008227642,
                    18.687758725016472,
                    37.046773740719790,
                    84.806353400839880,
                    -7.6179410928121190,
                    13.575780288737060,
                ],
            ),
            (
                2_692_552_334,
                [
                    327.90224517086690,
                    67.338698326469450,
                    25.207401197509327,
                    78.082485521810570,
                    53.162731842812860,
                    82.513845993045040,
                    36.425276182524954,
                    29.499403055932376,
                    -18.503329867802545,
                ],
            ),
            (
                481_692_528,
                [
                    355.27957004860300,
                    81.431488443359570,
                    33.261441966475610,
                    89.693326056348170,
                    64.288744678240250,
                    84.661782554981910,
                    45.865567063105660,
                    39.449488663086850,
                    -3.2575003559990843,
                ],
            ),
            (
                1_073_904_100,
                [
                    261.19684168089020,
                    62.913124966874050,
                    40.718361512208500,
                    99.239539298678540,
                    49.668818601036030,
                    70.745618103129080,
                    53.867453463634190,
                    -5.0830265922098326,
                    -32.822386869450240,
                ],
            ),
            (
                3_734_873_206,
                [
                    119.84832142132547,
                    22.681848386393990,
                    56.178449310897870,
                    116.56669043770763,
                    17.906925043592870,
                    39.194332697891850,
                    68.547225856322000,
                    -7.4736089456052750,
                    13.024174399350969,
                ],
            ),
        ];
        for (argb, expected) in cases {
            assert_cam(
                &Cam16::from_int(argb),
                expected,
                &format!("cam16({argb:#x})"),
            );
        }
    }

    /// Port of the Kotlin Cam16Test.kt scenarios (COLOR1 = 0xFFA420,
    /// COLOR2 = 0xC7B446 — 6-digit hex literals, i.e. alpha 0x00). Expected
    /// values: full-precision Java reference dumps for exactly those inputs.
    #[test]
    fn cam16_kotlin_scenarios_golden() {
        const COLOR1: u32 = 0x00FF_A420;
        const COLOR2: u32 = 0x00C7_B446;

        let cam1 = Cam16::from_int(COLOR1);
        let cam2 = Cam16::from_int(COLOR2);
        assert_cam(
            &cam1,
            [
                68.681399766963000,
                57.705327195900630,
                68.249227242292000,
                128.48086792791062,
                45.557352783155345,
                59.547016850931950,
                78.514032155751070,
                11.358119861455881,
                29.104150282633096,
            ],
            "cam1",
        );
        assert_cam(
            &cam2,
            [
                101.08022266089712,
                44.802225709751840,
                64.745337364066710,
                125.13933466624052,
                35.370578442447750,
                53.164797044449040,
                75.740268752110240,
                -4.9846526660808900,
                25.453490324266000,
            ],
            "cam2",
        );

        // distance (Kotlin Cam16Test.distance)
        let d12 = cam1.distance(&cam2);
        assert_close(d12, 8.3941882228845140, TOL, "distance(cam1, cam2)");
        assert_eq!(d12, cam2.distance(&cam1), "distance is symmetric");
        assert_eq!(cam1.distance(&cam1), 0.0, "distance to self is zero");

        // fromIntInViewingConditions with DEFAULT == fromInt
        assert_eq!(
            Cam16::from_int_in_viewing_conditions(COLOR1, &ViewingConditions::default()),
            cam1
        );

        // fromXyzInViewingConditions(1, 2, 3, DEFAULT)
        assert_cam(
            &Cam16::from_xyz_in_viewing_conditions(1.0, 2.0, 3.0, &ViewingConditions::default()),
            [
                194.72882036375935,
                32.775997709531300,
                11.149026200969645,
                51.928772951692300,
                25.876080477004640,
                70.590330670962100,
                17.581247980950838,
                -19.670187801535832,
                -5.1709538448754710,
            ],
            "fromXyz(1,2,3)",
        );

        // fromJch(1, 2, 3)
        assert_cam(
            &Cam16::from_jch(1.0, 2.0, 3.0),
            [
                3.0,
                2.0,
                1.0,
                15.552119782586114,
                1.5789652358609874,
                31.863353947005475,
                1.6881827209533270,
                1.5490818894083151,
                0.081183941751467430,
            ],
            "fromJch(1,2,3)",
        );

        // fromUcs(1, 2, 3) and fromUcsInViewingConditions(1, 2, 3, DEFAULT)
        let expected_ucs = [
            56.309932474020215,
            4.7599491694448940,
            0.59066745422327230,
            11.952564981907672,
            3.7578971315094343,
            56.071462911675620,
            1.0000000000000000,
            1.9999999999999998,
            2.9999999999999996,
        ];
        assert_cam(
            &Cam16::from_ucs(1.0, 2.0, 3.0),
            expected_ucs,
            "fromUcs(1,2,3)",
        );
        assert_cam(
            &Cam16::from_ucs_in_viewing_conditions(1.0, 2.0, 3.0, &ViewingConditions::default()),
            expected_ucs,
            "fromUcsInViewingConditions(1,2,3)",
        );

        // toInt / viewed (Kotlin Cam16Test.toInt / viewed)
        assert_eq!(cam1.to_int(), 0xFFFF_A420);
        assert_eq!(cam1.viewed(&ViewingConditions::default()), 0xFFFF_A420);

        // xyzInViewingConditions (Kotlin Cam16Test.xyzInViewingConditions*)
        let xyz = cam1.xyz_in_viewing_conditions(&ViewingConditions::default());
        assert_close(xyz[0], 54.770841173070350, TOL, "cam1.xyz[0]");
        assert_close(xyz[1], 47.915203251544330, TOL, "cam1.xyz[1]");
        assert_close(xyz[2], 7.7286136477093590, TOL, "cam1.xyz[2]");

        // The alpha channel is ignored by CAM16 (Java masks it out).
        assert_eq!(Cam16::from_int(0x00FF_A420), Cam16::from_int(0xFFFF_A420));
    }

    /// Port of typescript/hct/hct_test.ts "CAM to ARGB" (toBeCloseTo(x, 3)
    /// => tolerance 5e-4).
    #[test]
    fn cam16_primary_colors_golden() {
        // [argb, hue, chroma, j, m, s, q]
        let cases: [(u32, [f64; 6]); 5] = [
            (
                0xFFFF_0000,
                [27.408, 113.358, 46.445, 89.494, 91.890, 105.989],
            ),
            (
                0xFF00_FF00,
                [142.140, 108.410, 79.332, 85.588, 78.605, 138.520],
            ),
            (
                0xFF00_00FF,
                [282.788, 87.231, 25.466, 68.867, 93.675, 78.481],
            ),
            (0xFFFF_FFFF, [209.492, 2.869, 100.0, 2.265, 12.068, 155.521]),
            (0xFF00_0000, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        ];
        for (argb, expected) in cases {
            let cam = Cam16::from_int(argb);
            let actual = [cam.hue(), cam.chroma(), cam.j(), cam.m(), cam.s(), cam.q()];
            let names = ["hue", "chroma", "j", "m", "s", "q"];
            for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
                assert_close(*a, *e, 5e-4, &format!("{argb:#x}.{}", names[i]));
            }
        }
    }

    /// Port of typescript/hct/hct_test.ts "CAM to ARGB to CAM" plus the
    /// task-required roundtrip selection; all expected values verified
    /// against the Java reference (every selection color roundtrips exactly,
    /// alpha is forced opaque by the XYZ conversion).
    #[test]
    fn cam16_to_int_roundtrip() {
        for argb in [
            0xFF00_0000u32,
            0xFFFF_FFFF,
            0xFF77_7777,
            0xFF80_8080,
            0xFFFF_0000,
            0xFF00_FF00,
            0xFF00_00FF,
            0xFF00_0080,
            0xFFFF_A420,
            0xFFC7_B446,
            0xFF00_8673,
            0xFF12_3456,
        ] {
            assert_eq!(
                Cam16::from_int(argb).to_int(),
                argb,
                "CAM16 roundtrip failed for {argb:#x}"
            );
        }
        // Alpha is not preserved through the XYZ conversion (Java behavior).
        assert_eq!(Cam16::from_int(0x0000_FF00).to_int(), 0xFF00_FF00);
    }

    /// Port of HctTests.swift testCam16ToXyzWithoutArray/WithArray.
    #[test]
    fn cam16_xyz_of_red_golden() {
        let xyz =
            Cam16::from_int(0xFFFF_0000).xyz_in_viewing_conditions(&ViewingConditions::default());
        // Swift goldens (accuracy 0.01).
        assert_close(xyz[0], 41.23, 0.01, "xyz(red).x (swift)");
        assert_close(xyz[1], 21.26, 0.01, "xyz(red).y (swift)");
        assert_close(xyz[2], 1.93, 0.01, "xyz(red).z (swift)");
        // Full-precision Java reference dump.
        assert_close(xyz[0], 41.233892277184715, TOL, "xyz(red).x (java)");
        assert_close(xyz[1], 21.259999886797733, TOL, "xyz(red).y (java)");
        assert_close(xyz[2], 1.9321408317265414, TOL, "xyz(red).z (java)");
    }

    // ------------------------------------------------------------------
    // Hct (goldens: typescript/hct/hct_test.ts "ARGB to HCT"; Kotlin
    // HctTest.kt scenarios with Java reference dumps)
    // ------------------------------------------------------------------

    #[test]
    fn hct_golden() {
        // typescript/hct/hct_test.ts (toBeCloseTo(x, 2) => tol 5e-3).
        let green = Hct::from_int(0xFF00_FF00);
        assert_close(green.hue(), 142.139, 5e-3, "hct(green).hue (ts)");
        assert_close(green.chroma(), 108.410, 5e-3, "hct(green).chroma (ts)");
        assert_close(green.tone(), 87.737, 5e-3, "hct(green).tone (ts)");

        let blue = Hct::from_int(0xFF00_00FF);
        assert_close(blue.hue(), 282.788, 5e-3, "hct(blue).hue (ts)");
        assert_close(blue.chroma(), 87.230, 5e-3, "hct(blue).chroma (ts)");
        assert_close(blue.tone(), 32.302, 5e-3, "hct(blue).tone (ts)");

        let blue90 = Hct::from(282.788, 87.230, 90.0);
        assert_close(blue90.hue(), 282.239, 5e-3, "hct(blue,90).hue (ts)");
        assert_close(blue90.chroma(), 19.144, 5e-3, "hct(blue,90).chroma (ts)");
        assert_close(blue90.tone(), 90.035, 5e-3, "hct(blue,90).tone (ts)");

        // Kotlin HctTest.kt scenarios, full-precision Java reference dumps.
        let from = Hct::from(180.0, 50.0, 50.0);
        assert_eq!(from.to_int(), 0xFF00_8673);
        assert_close(
            from.hue(),
            180.30793297205588,
            TOL,
            "hct.from(180,50,50).hue",
        );
        assert_close(
            from.chroma(),
            41.727810518388765,
            TOL,
            "hct.from(180,50,50).chroma",
        );
        assert_close(
            from.tone(),
            49.843572640574550,
            TOL,
            "hct.from(180,50,50).tone",
        );

        // fromInt keeps the argb (including alpha) as-is.
        let green0 = Hct::from_int(0x0000_FF00);
        assert_eq!(green0.to_int(), 0x0000_FF00);
        assert_close(
            green0.hue(),
            142.13989350764567,
            TOL,
            "hct.fromInt(00FF00).hue",
        );
        assert_close(
            green0.chroma(),
            108.41006052028890,
            TOL,
            "hct.fromInt(00FF00).chroma",
        );
        assert_close(
            green0.tone(),
            87.737033473544220,
            TOL,
            "hct.fromInt(00FF00).tone",
        );

        let color1 = Hct::from_int(0x00FF_A420);
        assert_eq!(color1.to_int(), 0x00FF_A420);
        assert_close(color1.hue(), 68.681399766963000, TOL, "hct(COLOR1).hue");
        assert_close(
            color1.chroma(),
            57.705327195900630,
            TOL,
            "hct(COLOR1).chroma",
        );
        assert_close(color1.tone(), 74.771414139100510, TOL, "hct(COLOR1).tone");

        let color2 = Hct::from_int(0x00C7_B446);
        assert_close(color2.hue(), 101.08022266089712, TOL, "hct(COLOR2).hue");
        assert_close(
            color2.chroma(),
            44.802225709751840,
            TOL,
            "hct(COLOR2).chroma",
        );
        assert_close(color2.tone(), 73.040999915398260, TOL, "hct(COLOR2).tone");

        // Kotlin HctTest.inViewingConditions: defaultWithBackgroundLstar(50)
        // equals the default viewing conditions, so the color is unchanged
        // (alpha forced opaque through the CAM16 roundtrip).
        let vc50 = ViewingConditions::default_with_background_lstar(50.0);
        let rel = color1.in_viewing_conditions(&vc50);
        assert_eq!(rel.to_int(), 0xFFFF_A420);
        assert_close(rel.hue(), 68.681399766963000, TOL, "inVC(lstar50).hue");
        assert_close(
            rel.chroma(),
            57.705327195900630,
            TOL,
            "inVC(lstar50).chroma",
        );
        assert_close(rel.tone(), 74.771414139100510, TOL, "inVC(lstar50).tone");
    }

    /// Port of HctTests.swift testHctReturnsSufficientlyCloseColor and
    /// typescript/hct/hct_test.ts "CamSolver returns a sufficiently close
    /// color" (same tolerances: hue within 4.0, chroma within +2.5 and
    /// on the sRGB boundary if reduced by more than 2.5, tone within 0.5).
    #[test]
    fn hct_solver_returns_sufficiently_close_color() {
        for hue in (15..360).step_by(30) {
            for chroma in (0..=100).step_by(10) {
                for tone in (20..=80).step_by(10) {
                    let (h, c, t) = (hue as f64, chroma as f64, tone as f64);
                    let hct = Hct::from(h, c, t);
                    let what = format!("H{h} C{c} T{t}");
                    if chroma > 0 {
                        assert!(
                            (hct.hue() - h).abs() <= 4.0,
                            "{what}: hue {} too far from {h}",
                            hct.hue()
                        );
                    }
                    assert!(hct.chroma() >= 0.0, "{what}: negative chroma");
                    assert!(
                        hct.chroma() <= c + 2.5,
                        "{what}: chroma {} exceeds {}",
                        hct.chroma(),
                        c + 2.5
                    );
                    if hct.chroma() < c - 2.5 {
                        assert!(
                            color_is_on_boundary(hct.to_int()),
                            "{what}: reduced chroma but {:#x} not on sRGB boundary",
                            hct.to_int()
                        );
                    }
                    assert!(
                        (hct.tone() - t).abs() <= 0.5,
                        "{what}: tone {} too far from {t}",
                        hct.tone()
                    );
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // HctSolver (goldens: Kotlin HctSolverTest.kt scenarios with
    // full-precision Java reference dumps)
    // ------------------------------------------------------------------

    #[test]
    fn hct_solver_golden() {
        // Kotlin HctSolverTest.kt scenarios; COLOR2 = 0xC7B446 (alpha 0x00).
        let lstar = ColorUtils::lstar_from_argb(0x00C7_B446);
        assert_close(lstar, 73.040999915398260, TOL, "lstarFromArgb(COLOR2)");

        assert_eq!(
            HctSolver::solve_to_int(90.0, 50.0, lstar),
            0xFFD9_AE2E,
            "solveToInt(90, 50, lstar)"
        );
        assert_eq!(
            HctSolver::solve_to_int(90.0, 0.00009, lstar),
            0xFFB3_B3B3,
            "solveToInt(90, 0.00009, lstar)"
        );
        assert_eq!(
            HctSolver::solve_to_int(90.0, 0.00009, 0.00009),
            0xFF00_0000,
            "solveToInt(90, 0.00009, 0.00009)"
        );
        assert_eq!(
            HctSolver::solve_to_int(90.0, 50.0, 100.0),
            0xFFFF_FFFF,
            "solveToInt(90, 50, 100)"
        );
        assert_eq!(
            HctSolver::solve_to_int(90.0, 50.0, 50.0),
            0xFF93_7300,
            "solveToInt(90, 50, 50)"
        );

        // solveToCam (Kotlin HctSolverTest.solveToCam)
        let cam = HctSolver::solve_to_cam(90.0, 50.0, lstar);
        assert_eq!(cam.to_int(), 0xFFD9_AE2E);
        assert_cam(
            &cam,
            [
                89.932323407339780,
                50.033449537143160,
                65.163715033585760,
                125.54300231661979,
                39.500538724677030,
                56.092559095259396,
                76.076379126013690,
                0.033268639043225946,
                28.165598265456406,
            ],
            "solveToCam(90, 50, lstar)",
        );
    }

    /// Out-of-gamut / invalid inputs: behavior documented and verified
    /// against the Java reference (no panics; identical results).
    #[test]
    fn hct_solver_out_of_gamut_matches_java() {
        // Impossible chroma: gamut-mapped to the sRGB boundary (same result
        // as the maximum achievable chroma at this hue/tone).
        assert_eq!(HctSolver::solve_to_int(90.0, 500.0, 50.0), 0xFF93_7300);
        // Negative hue is sanitized (-90 -> 270).
        assert_eq!(HctSolver::solve_to_int(-90.0, 50.0, 50.0), 0xFF51_74C8);
        // Hue 720 sanitizes to 0.
        assert_eq!(HctSolver::solve_to_int(720.0, 50.0, 50.0), 0xFFB9_577A);
        // Tone below 0.0001 falls back to grayscale, clamped to black.
        assert_eq!(HctSolver::solve_to_int(90.0, 50.0, -10.0), 0xFF00_0000);
        // Tone above 99.9999 falls back to grayscale, clamped to white.
        assert_eq!(HctSolver::solve_to_int(90.0, 50.0, 150.0), 0xFFFF_FFFF);
        // Negative chroma (< 0.0001) falls back to grayscale of that L*.
        assert_eq!(HctSolver::solve_to_int(90.0, -5.0, 50.0), 0xFF77_7777);

        // Hct.from with impossible chroma: requested chroma is not
        // achievable; the returned color has maximized chroma on the gamut
        // boundary and its stored dimensions are re-derived from the result.
        let hct = Hct::from(90.0, 500.0, 50.0);
        assert_eq!(hct.to_int(), 0xFF93_7300);
        assert_close(hct.hue(), 90.452636872726400, TOL, "hct(90,500,50).hue");
        assert_close(
            hct.chroma(),
            44.138285782044490,
            TOL,
            "hct(90,500,50).chroma",
        );
        assert_close(hct.tone(), 50.054731310369990, TOL, "hct(90,500,50).tone");
    }

    /// NaN and infinite inputs must not panic and must produce exactly the
    /// Java reference results (all verified against the pinned revision).
    #[test]
    fn hct_solver_nan_infinity_matches_java() {
        assert_eq!(HctSolver::solve_to_int(f64::NAN, 50.0, 50.0), 0xFF00_0000);
        assert_eq!(HctSolver::solve_to_int(90.0, f64::NAN, 50.0), 0xFF00_0000);
        assert_eq!(HctSolver::solve_to_int(90.0, 50.0, f64::NAN), 0xFF00_0000);
        assert_eq!(
            HctSolver::solve_to_int(90.0, f64::INFINITY, 50.0),
            0xFF00_0000
        );
        assert_eq!(
            HctSolver::solve_to_int(f64::INFINITY, 50.0, 50.0),
            0xFF00_0000
        );
        assert_eq!(
            HctSolver::solve_to_int(90.0, 50.0, f64::INFINITY),
            0xFF00_0000
        );
        assert_eq!(
            HctSolver::solve_to_int(90.0, 50.0, f64::NEG_INFINITY),
            0xFF00_0000
        );

        let hct = Hct::from(f64::NAN, 50.0, 50.0);
        assert_eq!(hct.to_int(), 0xFF00_0000);
        assert_eq!(hct.hue(), 0.0);
        assert_eq!(hct.chroma(), 0.0);
        assert_close(hct.tone(), 0.0, 1e-12, "hct(NaN,50,50).tone");
    }

    // ------------------------------------------------------------------
    // HCT roundtrips (typescript/hct/hct_round_trip_test.ts + the
    // task-required selection, characterized against the Java reference)
    // ------------------------------------------------------------------

    /// Port of typescript/hct/hct_round_trip_test.ts: 512 of 16,777,216
    /// colors must survive fromInt -> from(hue, chroma, tone) -> toInt.
    #[test]
    fn hct_roundtrip_512_colors() {
        for r in (0..296).step_by(37) {
            for g in (0..296).step_by(37) {
                for b in (0..296).step_by(37) {
                    let argb = ColorUtils::argb_from_rgb(r.min(255), g.min(255), b.min(255));
                    let hct = Hct::from_int(argb);
                    let reconstructed = Hct::from(hct.hue(), hct.chroma(), hct.tone()).to_int();
                    assert_eq!(reconstructed, argb, "HCT roundtrip failed for {argb:#x}");
                }
            }
        }
    }

    /// Task-required roundtrip selection incl. boundary cases
    /// black/white/gray/red/green/blue. All values characterized against the
    /// Java reference (every color roundtrips exactly; Hct::from_int keeps
    /// the alpha channel, the solver path forces it opaque).
    #[test]
    fn hct_roundtrip_selection() {
        for argb in [
            0xFF00_0000u32, // black
            0xFFFF_FFFF,    // white
            0xFF77_7777,    // midgray
            0xFF80_8080,    // gray
            0xFFFF_0000,    // red
            0xFF00_FF00,    // green
            0xFF00_00FF,    // blue
            0xFF00_0080,    // dark blue
            0xFFFF_A420,    // orange (Kotlin COLOR1 with alpha)
            0xFFC7_B446,    // (Kotlin COLOR2 with alpha)
            0xFF00_8673,    // teal (Hct.from(180, 50, 50))
            0xFF12_3456,    // arbitrary
        ] {
            let hct = Hct::from_int(argb);
            assert_eq!(hct.to_int(), argb, "fromInt must store argb as-is");
            let reconstructed = Hct::from(hct.hue(), hct.chroma(), hct.tone()).to_int();
            assert_eq!(reconstructed, argb, "HCT roundtrip failed for {argb:#x}");
            assert_eq!(
                Cam16::from_int(argb).to_int(),
                argb,
                "CAM16 roundtrip failed for {argb:#x}"
            );
        }
        // Alpha-0 inputs: fromInt stores them as-is, the solver path returns
        // the opaque equivalent (Java reference behavior).
        let transparent_green = Hct::from_int(0x0000_FF00);
        assert_eq!(transparent_green.to_int(), 0x0000_FF00);
        assert_eq!(
            Hct::from(
                transparent_green.hue(),
                transparent_green.chroma(),
                transparent_green.tone()
            )
            .to_int(),
            0xFF00_FF00
        );
    }

    /// Port of HctTests.swift testColorRelativity* (12 cases). Expected
    /// values verified against the Java reference at bd811e4 (they match the
    /// Swift test literals exactly). `backgroundLstar` 0 is clamped to 0.1
    /// inside `ViewingConditions::make`, as in Java.
    #[test]
    fn hct_color_relativity_golden() {
        let adapting_luminance = 200.0 / PI * ColorUtils::y_from_lstar(50.0) / 100.0;
        assert_close(
            adapting_luminance,
            11.725677948856951,
            TOL,
            "default adapting luminance",
        );
        let in_black = ViewingConditions::make(
            ColorUtils::white_point_d65(),
            adapting_luminance,
            0.0,
            2.0,
            false,
        );
        let in_white = ViewingConditions::make(
            ColorUtils::white_point_d65(),
            adapting_luminance,
            100.0,
            2.0,
            false,
        );

        let cases = [
            (0xFFFF_0000u32, 0xFF9F_5C51, 0xFFFF_5D48), // red
            (0xFF00_FF00, 0xFFAC_D69D, 0xFF8E_FF77),    // green
            (0xFF00_00FF, 0xFF34_3654, 0xFF3F_49FF),    // blue
            (0xFFFF_FFFF, 0xFFFF_FFFF, 0xFFFF_FFFF),    // white
            (0xFF77_7777, 0xFF60_5F5F, 0xFF8E_8E8E),    // midgray
            (0xFF00_0000, 0xFF00_0000, 0xFF00_0000),    // black
        ];
        for (argb, expected_black, expected_white) in cases {
            let hct = Hct::from_int(argb);
            assert_eq!(
                hct.in_viewing_conditions(&in_black).to_int(),
                expected_black,
                "color relativity in black failed for {argb:#x}"
            );
            assert_eq!(
                hct.in_viewing_conditions(&in_white).to_int(),
                expected_white,
                "color relativity in white failed for {argb:#x}"
            );
        }
    }

    /// Setters and hue-class helpers, characterized against the Java
    /// reference (Dump3).
    #[test]
    fn hct_setters_and_hue_classes_match_java() {
        let mut hct = Hct::from_int(0xFFFF_A420);
        hct.set_tone(50.0);
        assert_eq!(hct.to_int(), 0xFFA9_6900);
        assert_close(hct.tone(), 50.142445927725870, TOL, "setTone(50).tone");
        assert_close(hct.hue(), 68.924477786590070, TOL, "setTone(50).hue");

        hct.set_hue(120.0);
        assert_eq!(hct.to_int(), 0xFF6F_7F1B);
        assert_close(hct.hue(), 120.04785694897832, TOL, "setHue(120).hue");
        assert_close(hct.tone(), 50.260234102477870, TOL, "setHue(120).tone");

        hct.set_chroma(10.0);
        assert_eq!(hct.to_int(), 0xFF77_7967);
        assert_close(
            hct.chroma(),
            10.158721359253434,
            TOL,
            "setChroma(10).chroma",
        );

        assert!(Hct::is_blue(250.0));
        assert!(!Hct::is_blue(270.0));
        assert!(Hct::is_yellow(105.0));
        assert!(!Hct::is_yellow(125.0));
        assert!(Hct::is_cyan(170.0));
        assert!(!Hct::is_cyan(207.0));
    }
}
