//! Dynamic Color scheme generation (SPEC_2025), ported from Google's
//! `material-color-utilities` (Java) at revision
//! **bd811e4ca2ab94c4ce3cadc89c19b1820b9704b3** — the revision pinned by
//! MaterialKolor 6.1.0, which Metrolist uses for Dynamic Color. This is
//! slice 2b of the theme port: `ColorSpec` (SPEC_2025 + the SPEC_2021 base it
//! extends), `DynamicScheme`, the `MaterialDynamicColors` role definitions and
//! the nine scheme variants Metrolist offers.
//!
//! Sources (all at that revision, under `/tmp/mcu-upstream-java/java/`):
//!
//! - `dynamiccolor/Variant.java`, `TonePolarity.java`, `ContrastCurve.java`,
//!   `ToneDeltaPair.java` — ported 1:1 as [`Variant`], [`TonePolarity`],
//!   [`ContrastCurve`], [`ToneDeltaPair`].
//! - `dynamiccolor/ColorSpec.java` + `ColorSpec2021.java` + `ColorSpec2025.java`
//!   and `ColorSpecs.java` — ported as the per-role field accessors
//!   ([`role_tone_fn`], [`role_background`], ...) plus the two resolution
//!   algorithms [`get_tone_2021`] / [`get_tone_2025`] and
//!   [`get_hct_2021`] / [`get_hct_2025`], and the scheme-palette getters
//!   ([`get_primary_palette`] etc.). Metrolist uses *exclusively* SPEC_2025
//!   (CommonTheme.kt: `generatedColorScheme` with `specVersion = SPEC_2025`),
//!   so SPEC_2026 is not ported (see deviations). SPEC_2021 *is* ported
//!   because the upstream spec-version fallback (see
//!   [`DynamicScheme::maybe_fallback_spec_version`]) resolves several
//!   variants requested as SPEC_2025 to an effective SPEC_2021.
//! - `dynamiccolor/DynamicColor.java` — ported as the [`Role`] enum plus the
//!   static helpers [`foreground_tone`], [`tone_prefers_light_foreground`],
//!   [`tone_allows_light_foreground`]. Java models each role as a
//!   `DynamicColor` object graph of closures; this port models the fixed role
//!   inventory as an enum with per-role accessor functions, which is
//!   semantically identical (see deviations).
//! - `dynamiccolor/DynamicScheme.java` — ported as [`DynamicScheme`]
//!   (constructor, spec-version fallback, `getPiecewiseValue` /
//!   `getRotatedHue`, role getters). `dynamiccolor/MaterialDynamicColors.java`
//!   is folded into the [`Role`] enum + [`DynamicScheme`] role getters.
//! - `scheme/SchemeTonalSpot.java`, `SchemeNeutral.java`, `SchemeVibrant.java`,
//!   `SchemeExpressive.java`, `SchemeRainbow.java`, `SchemeFruitSalad.java`,
//!   `SchemeMonochrome.java`, `SchemeContent.java`, `SchemeFidelity.java` —
//!   ported as the [`DynamicScheme`] variant constructors
//!   ([`DynamicScheme::tonal_spot`] etc.). `scheme/SchemeCmf.java` is **not**
//!   ported: Metrolist does not use the Cmf variant (see deviations).
//!   `scheme/Scheme.java` (the deprecated static-role class, 822 lines) is
//!   **not** ported either — it is superseded by `DynamicScheme` and shares
//!   no code with it; the role getters live on `DynamicScheme` itself.
//! - `dislike/DislikeAnalyzer.java` and `temperature/TemperatureCache.java` —
//!   ported as [`DislikeAnalyzer`] / [`TemperatureCache`] because the
//!   FIDELITY/CONTENT palette and tone paths need them
//!   (`ColorSpec2021.getTertiaryPalette`, `tertiaryContainer` tone).
//!
//! # Verification
//
//! The golden values in the tests come from two independent sources, never
//! from the code under test:
//!
//! 1. `UpstreamRoleGoldenData.kt` in MaterialKolor
//!    (`material-color-utilities/src/commonTest/kotlin/com/materialkolor/
//!    conformance/`) — generated from the raw upstream *Kotlin* at the pinned
//!    revision. All six SPEC_2025-labeled rows (Neutral, Fidelity, FruitSalad
//!    x light-PHONE-ff6750a4-contrast0 / dark-WATCH-ffff0000,ff3498db-
//!    contrast1) are verified against this fixture verbatim.
//! 2. Full-precision dumps of the pinned Java reference itself (compiled with
//!    `javac` from `/tmp/mcu-upstream-java/java` at revision bd811e4), for
//!    every variant x {PHONE light c0, PHONE dark c0, WATCH light c1, WATCH
//!    dark c1} @ requested SPEC_2025 (and SPEC_2021). The Java reference was
//!    itself cross-checked against the MaterialKolor fixture: all 12
//!    SPEC_2021/SPEC_2025-labeled fixture rows match the Java dumps
//!    bit-exactly (0 mismatches), which validates using the Java dumps as the
//!    expected-value source for the combinations the fixture does not cover.
//!
//! Note on the fixture labels: the upstream constructor applies
//! `maybeFallbackSpecVersion`, so rows *labeled* `Fidelity|SPEC_2025` /
//! `FruitSalad|SPEC_2025` actually resolve with an *effective* SPEC_2021
//! (palettes are still built from the requested SPEC_2025 getters). The
//! fixture values encode exactly that hybrid behavior, and so does this port.
//!
//! # Ported API
//!
//! - [`Variant`], [`TonePolarity`], [`ContrastCurve`], [`DeltaConstraint`],
//!   [`ToneDeltaPair`], [`SpecVersion`], [`Platform`], [`Role`].
//! - [`DynamicScheme`]: [`DynamicScheme::new`], the nine variant constructors,
//!   [`DynamicScheme::with_mode`] (Java `DynamicScheme.from`),
//!   [`DynamicScheme::get_piecewise_value`], [`DynamicScheme::get_rotated_hue`],
//!   [`DynamicScheme::role_argb`] / [`DynamicScheme::role_hct`] /
//!   [`DynamicScheme::role_tone`] plus one named ARGB getter per role.
//! - [`MaterialDynamicColors`]: the role inventory as [`Role::ALL`] with
//!   [`Role::name`] (Java `DynamicColor.name`) and [`Role::golden_name`]
//!   (the camelCase names used by the MaterialKolor conformance fixture).
//!
//! # Documented deviations from the Java original
//!
//! - **Role model**: Java builds a fresh `DynamicColor` object graph (closures
//!   over `DynamicScheme`) on every `MaterialDynamicColors` call and dispatches
//!   each field per spec version via `Builder.extendSpecVersion`. This port
//!   models the fixed role inventory as the [`Role`] enum; each Java field
//!   (palette / tone / isBackground / background / secondBackground /
//!   contrastCurve / toneDeltaPair / chromaMultiplier / opacity) becomes an
//!   accessor function that reproduces the exact per-spec-version dispatch,
//!   including the cases where a SPEC_2025 extension leaves a field `null`
//!   (the extension *replaces* the base field with null, it does not fall
//!   back) and the four `*Dim` roles, which `ColorSpec2025` defines as fresh
//!   colors without `extendSpecVersion` and which therefore use their
//!   SPEC_2025 definition at *every* effective spec version. Name-based
//!   comparisons in the Java algorithms (`color.name.equals(roleA.name)`,
//!   `name.endsWith("_fixed_dim")`) become role-identity comparisons; role
//!   names are unique, so this is equivalent.
//! - **SPEC_2026 not ported**: Metrolist requests SPEC_2025 exclusively.
//!   Requesting [`SpecVersion::Spec2026`] panics with a clear message.
//!   This is safe because at the pinned revision a requested SPEC_2025 can
//!   never produce an effective SPEC_2026, and the SPEC_2026 extensions in
//!   `ColorSpec2026` (which `MaterialDynamicColors` delegates to) can never
//!   activate for an effective spec <= SPEC_2025 — they collapse onto the
//!   SPEC_2025 definitions ported here.
//! - **SchemeCmf not ported** (Metrolist does not use Cmf); `Variant::Cmf`
//!   exists for enum completeness but the palette getters panic for it,
//!   mirroring the Java `IllegalArgumentException` for unsupported variants.
//! - **`scheme/Scheme.java` not ported**: deprecated, superseded by
//!   `DynamicScheme`, no shared code.
//! - **Android-only roles not ported** (`controlActivated`, `controlNormal`,
//!   `controlHighlight`, `textPrimaryInverse`, ...): they are not part of the
//!   59-role conformance inventory and no ported role references them, so
//!   they are unreachable in the resolution graph. This also removes the only
//!   user of `DynamicColor.opacity`.
//! - **Java `Math` semantics**: `Math.round` (half towards +infinity) is
//!   replicated by [`java_round`]; `Math.max`/`Math.min` (NaN-propagating,
//!   +0.0 wins over -0.0) by [`java_max`] / [`java_min`]; `Math.toRadians` /
//!   `Math.toDegrees` use the Java operation order (`deg / 180.0 * PI` resp.
//!   `rad * 180.0 / PI`). `Math.atan2`/`hypot`/`pow`/`cos` (used only by
//!   [`TemperatureCache::raw_temperature`]) map to the Rust `f64` methods;
//!   HotSpot intrinsics for these can differ from the system libm by ~1 ulp,
//!   which could in principle flip near-tie comparisons inside the
//!   temperature cache — the golden tests (which exercise the FIDELITY and
//!   CONTENT temperature-cache paths) show no such divergence for the
//!   verified combinations.
//! - **`TonalPalette` API**: beyond the slice-API contract (`from_int` /
//!   `from_hct` / `tone` / `hct`), this file also calls
//!   `TonalPalette::from_hue_and_chroma(hue, chroma)` (Java
//!   `TonalPalette.fromHueAndChroma`, including the Java `KeyColor` binary
//!   search for the key color), `hue()`, `chroma()` and `key_color()` (Java
//!   `getHue` / `getChroma` / `getKeyColor`), and requires `TonalPalette:
//!   Clone` (for [`DynamicScheme::with_mode`]; Java shares the palette
//!   references, which is semantically identical because the palette cache is
//!   pure memoization). All of these are provided by the parallel slice's
//!   `theme/palette.rs`; this file was verified against that real
//!   implementation (not a stub).
//! - ARGB colors are `u32` (`0xAARRGGBB`) instead of Java's signed `int`;
//!   bit patterns are identical.

// The role field accessors are large match statements mirroring the Java
// role definitions one-to-one; clippy's line-count lints would flag them.
#![allow(clippy::too_many_lines)]

use crate::theme::color::{ColorUtils, Contrast, Hct, MathUtils};
use crate::theme::palette::TonalPalette;

/// Java `Math.round(double)`: rounds half towards positive infinity and
/// returns a `long`.
fn java_round(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

/// Java `Math.max(double, double)`: NaN-propagating, +0.0 greater than -0.0.
fn java_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else if b > a {
        b
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_positive() {
            a
        } else {
            b
        }
    } else {
        a
    }
}

/// Java `Math.min(double, double)`: NaN-propagating, -0.0 less than +0.0.
fn java_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b {
        a
    } else if b < a {
        b
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_negative() {
            a
        } else {
            b
        }
    } else {
        a
    }
}

/// Java `Math.toRadians`: operation order `deg / 180.0 * PI`.
fn java_to_radians(deg: f64) -> f64 {
    deg / 180.0 * std::f64::consts::PI
}

/// Java `Math.toDegrees`: operation order `rad * 180.0 / PI`.
fn java_to_degrees(rad: f64) -> f64 {
    rad * 180.0 / std::f64::consts::PI
}

/// Themes for Dynamic Color. (`dynamiccolor/Variant.java`.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// Monochrome theme.
    Monochrome,
    /// Neutral theme.
    Neutral,
    /// Tonal spot theme.
    TonalSpot,
    /// Vibrant theme.
    Vibrant,
    /// Expressive theme.
    Expressive,
    /// Fidelity theme.
    Fidelity,
    /// Content theme.
    Content,
    /// Rainbow theme.
    Rainbow,
    /// Fruit salad theme.
    FruitSalad,
    /// Cmf theme (not ported; Metrolist does not use it).
    Cmf,
}

/// Describes the relationship in lightness between two colors.
/// (`dynamiccolor/TonePolarity.java`.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TonePolarity {
    /// The first role is darker than the second.
    Darker,
    /// The first role is lighter than the second.
    Lighter,
    /// Darker relative to the surface trend (dark mode).
    RelativeDarker,
    /// Lighter relative to the surface trend (light mode).
    RelativeLighter,
    /// Deprecated in Java; the nearer role of a pair.
    Nearer,
    /// Deprecated in Java; the farther role of a pair.
    Farther,
}

/// A value that changes with the contrast level. The four values correspond
/// to contrast levels -1.0, 0.0, 0.5, and 1.0, respectively.
/// (`dynamiccolor/ContrastCurve.java`.)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContrastCurve {
    /// Value for contrast level -1.0.
    pub low: f64,
    /// Value for contrast level 0.0.
    pub normal: f64,
    /// Value for contrast level 0.5.
    pub medium: f64,
    /// Value for contrast level 1.0.
    pub high: f64,
}

impl ContrastCurve {
    /// Creates a `ContrastCurve`.
    pub fn new(low: f64, normal: f64, medium: f64, high: f64) -> ContrastCurve {
        ContrastCurve {
            low,
            normal,
            medium,
            high,
        }
    }

    /// Returns the value at a given contrast level. 0.0 is the default
    /// (normal); -1.0 is the lowest; 1.0 is the highest.
    pub fn get(&self, contrast_level: f64) -> f64 {
        if contrast_level <= -1.0 {
            self.low
        } else if contrast_level < 0.0 {
            MathUtils::lerp(self.low, self.normal, (contrast_level - -1.0) / 1.0)
        } else if contrast_level < 0.5 {
            MathUtils::lerp(self.normal, self.medium, (contrast_level - 0.0) / 0.5)
        } else if contrast_level < 1.0 {
            MathUtils::lerp(self.medium, self.high, (contrast_level - 0.5) / 0.5)
        } else {
            self.high
        }
    }
}

/// How to fulfill a tone delta pair constraint.
/// (`dynamiccolor/ToneDeltaPair.java` `DeltaConstraint`.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeltaConstraint {
    /// The tones must have exactly the requested distance.
    Exact,
    /// The tones must be at least as close as requested.
    Nearer,
    /// The tones must be at least as far apart as requested.
    Farther,
}

/// Documents a constraint between two roles, in which their tones must have a
/// certain distance from each other. (`dynamiccolor/ToneDeltaPair.java`.)
///
/// Unlike the Java original, the roles are [`Role`] values instead of
/// `DynamicColor` object references; role identity replaces the Java
/// name-based comparisons.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToneDeltaPair {
    /// The first role in a pair.
    pub role_a: Role,
    /// The second role in a pair.
    pub role_b: Role,
    /// Required difference between tones. Absolute value.
    pub delta: f64,
    /// The relative relation between the tones of role A and role B.
    pub polarity: TonePolarity,
    /// Whether the two roles should stay on the same side of the "awkward
    /// zone" (T50-59).
    pub stay_together: bool,
    /// How to fulfill the tone delta pair constraint.
    pub constraint: DeltaConstraint,
}

impl ToneDeltaPair {
    /// Java 5-argument constructor: `stayTogether` is explicit, the constraint
    /// is [`DeltaConstraint::Exact`].
    pub fn new(
        role_a: Role,
        role_b: Role,
        delta: f64,
        polarity: TonePolarity,
        stay_together: bool,
    ) -> ToneDeltaPair {
        ToneDeltaPair {
            role_a,
            role_b,
            delta,
            polarity,
            stay_together,
            constraint: DeltaConstraint::Exact,
        }
    }

    /// Java 6-argument constructor: `stayTogether` is always true.
    pub fn with_constraint(
        role_a: Role,
        role_b: Role,
        delta: f64,
        polarity: TonePolarity,
        constraint: DeltaConstraint,
    ) -> ToneDeltaPair {
        ToneDeltaPair {
            role_a,
            role_b,
            delta,
            polarity,
            stay_together: true,
            constraint,
        }
    }
}

/// All available spec versions. (`dynamiccolor/ColorSpec.java` `SpecVersion`.)
///
/// The declaration order matches the Java enum order and defines the
/// `compareTo` ordering used by the spec-version dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SpecVersion {
    /// The 2021 spec.
    Spec2021,
    /// The 2025 spec (the only version Metrolist requests).
    Spec2025,
    /// The 2026 spec (not ported; requesting it panics).
    Spec2026,
}

/// The platform on which a scheme is intended to be used.
/// (`dynamiccolor/DynamicScheme.java` `Platform`.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// Phone platform.
    Phone,
    /// Watch platform.
    Watch,
}

/// A named color role ("token") in the Material Design system.
///
/// This enum is the port of the `DynamicColor` object graph that Java's
/// `MaterialDynamicColors` / `ColorSpec` implementations build: every role
/// that appears in the 59-role MaterialKolor conformance inventory
/// (`UpstreamRoleGoldenData.kt`) is a variant here, in the same order.
/// Roles are resolved against a [`DynamicScheme`] via
/// [`DynamicScheme::role_argb`], [`DynamicScheme::role_hct`] and
/// [`DynamicScheme::role_tone`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// `primary_palette_key_color`
    PrimaryPaletteKeyColor,
    /// `secondary_palette_key_color`
    SecondaryPaletteKeyColor,
    /// `tertiary_palette_key_color`
    TertiaryPaletteKeyColor,
    /// `neutral_palette_key_color`
    NeutralPaletteKeyColor,
    /// `neutral_variant_palette_key_color`
    NeutralVariantPaletteKeyColor,
    /// `error_palette_key_color`
    ErrorPaletteKeyColor,
    /// `background`
    Background,
    /// `on_background`
    OnBackground,
    /// `surface`
    Surface,
    /// `surface_dim`
    SurfaceDim,
    /// `surface_bright`
    SurfaceBright,
    /// `surface_container_lowest`
    SurfaceContainerLowest,
    /// `surface_container_low`
    SurfaceContainerLow,
    /// `surface_container`
    SurfaceContainer,
    /// `surface_container_high`
    SurfaceContainerHigh,
    /// `surface_container_highest`
    SurfaceContainerHighest,
    /// `on_surface`
    OnSurface,
    /// `surface_variant`
    SurfaceVariant,
    /// `on_surface_variant`
    OnSurfaceVariant,
    /// `inverse_surface`
    InverseSurface,
    /// `inverse_on_surface`
    InverseOnSurface,
    /// `outline`
    Outline,
    /// `outline_variant`
    OutlineVariant,
    /// `shadow`
    Shadow,
    /// `scrim`
    Scrim,
    /// `surface_tint`
    SurfaceTint,
    /// `primary`
    Primary,
    /// `primary_dim`
    PrimaryDim,
    /// `on_primary`
    OnPrimary,
    /// `primary_container`
    PrimaryContainer,
    /// `on_primary_container`
    OnPrimaryContainer,
    /// `inverse_primary`
    InversePrimary,
    /// `primary_fixed`
    PrimaryFixed,
    /// `primary_fixed_dim`
    PrimaryFixedDim,
    /// `on_primary_fixed`
    OnPrimaryFixed,
    /// `on_primary_fixed_variant`
    OnPrimaryFixedVariant,
    /// `secondary`
    Secondary,
    /// `secondary_dim`
    SecondaryDim,
    /// `on_secondary`
    OnSecondary,
    /// `secondary_container`
    SecondaryContainer,
    /// `on_secondary_container`
    OnSecondaryContainer,
    /// `secondary_fixed`
    SecondaryFixed,
    /// `secondary_fixed_dim`
    SecondaryFixedDim,
    /// `on_secondary_fixed`
    OnSecondaryFixed,
    /// `on_secondary_fixed_variant`
    OnSecondaryFixedVariant,
    /// `tertiary`
    Tertiary,
    /// `tertiary_dim`
    TertiaryDim,
    /// `on_tertiary`
    OnTertiary,
    /// `tertiary_container`
    TertiaryContainer,
    /// `on_tertiary_container`
    OnTertiaryContainer,
    /// `tertiary_fixed`
    TertiaryFixed,
    /// `tertiary_fixed_dim`
    TertiaryFixedDim,
    /// `on_tertiary_fixed`
    OnTertiaryFixed,
    /// `on_tertiary_fixed_variant`
    OnTertiaryFixedVariant,
    /// `error`
    Error,
    /// `error_dim`
    ErrorDim,
    /// `on_error`
    OnError,
    /// `error_container`
    ErrorContainer,
    /// `on_error_container`
    OnErrorContainer,
}

impl Role {
    /// All 59 roles, in the order of the MaterialKolor conformance fixture
    /// (`UpstreamRoleGoldenTest.roleArgb`).
    pub const ALL: [Role; 59] = [
        Role::PrimaryPaletteKeyColor,
        Role::SecondaryPaletteKeyColor,
        Role::TertiaryPaletteKeyColor,
        Role::NeutralPaletteKeyColor,
        Role::NeutralVariantPaletteKeyColor,
        Role::ErrorPaletteKeyColor,
        Role::Background,
        Role::OnBackground,
        Role::Surface,
        Role::SurfaceDim,
        Role::SurfaceBright,
        Role::SurfaceContainerLowest,
        Role::SurfaceContainerLow,
        Role::SurfaceContainer,
        Role::SurfaceContainerHigh,
        Role::SurfaceContainerHighest,
        Role::OnSurface,
        Role::SurfaceVariant,
        Role::OnSurfaceVariant,
        Role::InverseSurface,
        Role::InverseOnSurface,
        Role::Outline,
        Role::OutlineVariant,
        Role::Shadow,
        Role::Scrim,
        Role::SurfaceTint,
        Role::Primary,
        Role::PrimaryDim,
        Role::OnPrimary,
        Role::PrimaryContainer,
        Role::OnPrimaryContainer,
        Role::InversePrimary,
        Role::PrimaryFixed,
        Role::PrimaryFixedDim,
        Role::OnPrimaryFixed,
        Role::OnPrimaryFixedVariant,
        Role::Secondary,
        Role::SecondaryDim,
        Role::OnSecondary,
        Role::SecondaryContainer,
        Role::OnSecondaryContainer,
        Role::SecondaryFixed,
        Role::SecondaryFixedDim,
        Role::OnSecondaryFixed,
        Role::OnSecondaryFixedVariant,
        Role::Tertiary,
        Role::TertiaryDim,
        Role::OnTertiary,
        Role::TertiaryContainer,
        Role::OnTertiaryContainer,
        Role::TertiaryFixed,
        Role::TertiaryFixedDim,
        Role::OnTertiaryFixed,
        Role::OnTertiaryFixedVariant,
        Role::Error,
        Role::ErrorDim,
        Role::OnError,
        Role::ErrorContainer,
        Role::OnErrorContainer,
    ];

    /// The Java `DynamicColor.name` of this role (snake_case).
    pub fn name(self) -> &'static str {
        match self {
            Role::PrimaryPaletteKeyColor => "primary_palette_key_color",
            Role::SecondaryPaletteKeyColor => "secondary_palette_key_color",
            Role::TertiaryPaletteKeyColor => "tertiary_palette_key_color",
            Role::NeutralPaletteKeyColor => "neutral_palette_key_color",
            Role::NeutralVariantPaletteKeyColor => "neutral_variant_palette_key_color",
            Role::ErrorPaletteKeyColor => "error_palette_key_color",
            Role::Background => "background",
            Role::OnBackground => "on_background",
            Role::Surface => "surface",
            Role::SurfaceDim => "surface_dim",
            Role::SurfaceBright => "surface_bright",
            Role::SurfaceContainerLowest => "surface_container_lowest",
            Role::SurfaceContainerLow => "surface_container_low",
            Role::SurfaceContainer => "surface_container",
            Role::SurfaceContainerHigh => "surface_container_high",
            Role::SurfaceContainerHighest => "surface_container_highest",
            Role::OnSurface => "on_surface",
            Role::SurfaceVariant => "surface_variant",
            Role::OnSurfaceVariant => "on_surface_variant",
            Role::InverseSurface => "inverse_surface",
            Role::InverseOnSurface => "inverse_on_surface",
            Role::Outline => "outline",
            Role::OutlineVariant => "outline_variant",
            Role::Shadow => "shadow",
            Role::Scrim => "scrim",
            Role::SurfaceTint => "surface_tint",
            Role::Primary => "primary",
            Role::PrimaryDim => "primary_dim",
            Role::OnPrimary => "on_primary",
            Role::PrimaryContainer => "primary_container",
            Role::OnPrimaryContainer => "on_primary_container",
            Role::InversePrimary => "inverse_primary",
            Role::PrimaryFixed => "primary_fixed",
            Role::PrimaryFixedDim => "primary_fixed_dim",
            Role::OnPrimaryFixed => "on_primary_fixed",
            Role::OnPrimaryFixedVariant => "on_primary_fixed_variant",
            Role::Secondary => "secondary",
            Role::SecondaryDim => "secondary_dim",
            Role::OnSecondary => "on_secondary",
            Role::SecondaryContainer => "secondary_container",
            Role::OnSecondaryContainer => "on_secondary_container",
            Role::SecondaryFixed => "secondary_fixed",
            Role::SecondaryFixedDim => "secondary_fixed_dim",
            Role::OnSecondaryFixed => "on_secondary_fixed",
            Role::OnSecondaryFixedVariant => "on_secondary_fixed_variant",
            Role::Tertiary => "tertiary",
            Role::TertiaryDim => "tertiary_dim",
            Role::OnTertiary => "on_tertiary",
            Role::TertiaryContainer => "tertiary_container",
            Role::OnTertiaryContainer => "on_tertiary_container",
            Role::TertiaryFixed => "tertiary_fixed",
            Role::TertiaryFixedDim => "tertiary_fixed_dim",
            Role::OnTertiaryFixed => "on_tertiary_fixed",
            Role::OnTertiaryFixedVariant => "on_tertiary_fixed_variant",
            Role::Error => "error",
            Role::ErrorDim => "error_dim",
            Role::OnError => "on_error",
            Role::ErrorContainer => "error_container",
            Role::OnErrorContainer => "on_error_container",
        }
    }

    /// The camelCase role name used by the MaterialKolor conformance fixture
    /// (`UpstreamRoleGoldenData.kt`).
    pub fn golden_name(self) -> &'static str {
        match self {
            Role::PrimaryPaletteKeyColor => "primaryPaletteKeyColor",
            Role::SecondaryPaletteKeyColor => "secondaryPaletteKeyColor",
            Role::TertiaryPaletteKeyColor => "tertiaryPaletteKeyColor",
            Role::NeutralPaletteKeyColor => "neutralPaletteKeyColor",
            Role::NeutralVariantPaletteKeyColor => "neutralVariantPaletteKeyColor",
            Role::ErrorPaletteKeyColor => "errorPaletteKeyColor",
            Role::Background => "background",
            Role::OnBackground => "onBackground",
            Role::Surface => "surface",
            Role::SurfaceDim => "surfaceDim",
            Role::SurfaceBright => "surfaceBright",
            Role::SurfaceContainerLowest => "surfaceContainerLowest",
            Role::SurfaceContainerLow => "surfaceContainerLow",
            Role::SurfaceContainer => "surfaceContainer",
            Role::SurfaceContainerHigh => "surfaceContainerHigh",
            Role::SurfaceContainerHighest => "surfaceContainerHighest",
            Role::OnSurface => "onSurface",
            Role::SurfaceVariant => "surfaceVariant",
            Role::OnSurfaceVariant => "onSurfaceVariant",
            Role::InverseSurface => "inverseSurface",
            Role::InverseOnSurface => "inverseOnSurface",
            Role::Outline => "outline",
            Role::OutlineVariant => "outlineVariant",
            Role::Shadow => "shadow",
            Role::Scrim => "scrim",
            Role::SurfaceTint => "surfaceTint",
            Role::Primary => "primary",
            Role::PrimaryDim => "primaryDim",
            Role::OnPrimary => "onPrimary",
            Role::PrimaryContainer => "primaryContainer",
            Role::OnPrimaryContainer => "onPrimaryContainer",
            Role::InversePrimary => "inversePrimary",
            Role::PrimaryFixed => "primaryFixed",
            Role::PrimaryFixedDim => "primaryFixedDim",
            Role::OnPrimaryFixed => "onPrimaryFixed",
            Role::OnPrimaryFixedVariant => "onPrimaryFixedVariant",
            Role::Secondary => "secondary",
            Role::SecondaryDim => "secondaryDim",
            Role::OnSecondary => "onSecondary",
            Role::SecondaryContainer => "secondaryContainer",
            Role::OnSecondaryContainer => "onSecondaryContainer",
            Role::SecondaryFixed => "secondaryFixed",
            Role::SecondaryFixedDim => "secondaryFixedDim",
            Role::OnSecondaryFixed => "onSecondaryFixed",
            Role::OnSecondaryFixedVariant => "onSecondaryFixedVariant",
            Role::Tertiary => "tertiary",
            Role::TertiaryDim => "tertiaryDim",
            Role::OnTertiary => "onTertiary",
            Role::TertiaryContainer => "tertiaryContainer",
            Role::OnTertiaryContainer => "onTertiaryContainer",
            Role::TertiaryFixed => "tertiaryFixed",
            Role::TertiaryFixedDim => "tertiaryFixedDim",
            Role::OnTertiaryFixed => "onTertiaryFixed",
            Role::OnTertiaryFixedVariant => "onTertiaryFixedVariant",
            Role::Error => "error",
            Role::ErrorDim => "errorDim",
            Role::OnError => "onError",
            Role::ErrorContainer => "errorContainer",
            Role::OnErrorContainer => "onErrorContainer",
        }
    }
}

/// The role inventory of `dynamiccolor/MaterialDynamicColors.java`: the 59
/// named colors ("tokens", "roles") of the Material Design system, as the
/// [`Role`] enum. Java's `MaterialDynamicColors` methods return `DynamicColor`
/// handles; here the roles are the enum variants and resolution happens via
/// [`DynamicScheme::role_argb`] / [`DynamicScheme::role_hct`] /
/// [`DynamicScheme::role_tone`].
pub struct MaterialDynamicColors;

impl MaterialDynamicColors {
    /// All dynamic colors in the Material Design system (the 59 ported roles,
    /// in fixture order).
    pub fn all_dynamic_colors() -> &'static [Role] {
        &Role::ALL
    }
}

/// Provides important settings for creating colors dynamically, and 6 color
/// palettes. (`dynamiccolor/DynamicScheme.java`.)
///
/// Requires: 1. a color (source color), 2. a theme ([`Variant`]), 3. whether
/// or not it is dark mode, 4. a contrast level (-1 to 1).
///
/// Note the upstream spec-version fallback: the *requested* spec version is
/// used to build the palettes (via the [`get_primary_palette`] etc. getters),
/// but the stored [`DynamicScheme::spec_version`] is the *effective* version
/// after [`DynamicScheme::maybe_fallback_spec_version`], and role resolution
/// dispatches on the effective version. For example, a `Fidelity` scheme
/// requested as SPEC_2025 stores an effective SPEC_2021.
#[derive(Debug, Clone)]
pub struct DynamicScheme {
    /// The source color of the scheme in ARGB format.
    pub source_color_argb: u32,
    /// The source color of the scheme in HCT format (the first seed).
    pub source_color_hct: Hct,
    /// The source colors of the theme as HCT colors (seed list).
    pub source_color_hct_list: Vec<Hct>,
    /// The variant of the scheme.
    pub variant: Variant,
    /// Whether or not the scheme is dark mode.
    pub is_dark: bool,
    /// The platform on which this scheme is intended to be used.
    pub platform: Platform,
    /// Value from -1 to 1. -1 represents minimum contrast, 0 the standard
    /// design, and 1 maximum contrast.
    pub contrast_level: f64,
    /// The *effective* spec version of the scheme (after the upstream
    /// fallback; may differ from the requested version).
    pub spec_version: SpecVersion,
    /// The primary tonal palette.
    pub primary_palette: TonalPalette,
    /// The secondary tonal palette.
    pub secondary_palette: TonalPalette,
    /// The tertiary tonal palette.
    pub tertiary_palette: TonalPalette,
    /// The neutral tonal palette.
    pub neutral_palette: TonalPalette,
    /// The neutral variant tonal palette.
    pub neutral_variant_palette: TonalPalette,
    /// The error tonal palette.
    pub error_palette: TonalPalette,
}

impl DynamicScheme {
    /// Full constructor, mirroring the Java `DynamicScheme(List<Hct>, Variant,
    /// boolean, double, Platform, SpecVersion, TonalPalette x5,
    /// Optional<TonalPalette>)` constructor.
    ///
    /// Applies [`DynamicScheme::maybe_fallback_spec_version`] to the requested
    /// `spec_version` and defaults a missing error palette to
    /// `TonalPalette.fromHueAndChroma(25.0, 84.0)`, like the Java original.
    ///
    /// # Panics
    ///
    /// Panics if `source_color_hct_list` is empty (Java throws
    /// `IllegalArgumentException`).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        source_color_hct_list: Vec<Hct>,
        variant: Variant,
        is_dark: bool,
        contrast_level: f64,
        platform: Platform,
        spec_version: SpecVersion,
        primary_palette: TonalPalette,
        secondary_palette: TonalPalette,
        tertiary_palette: TonalPalette,
        neutral_palette: TonalPalette,
        neutral_variant_palette: TonalPalette,
        error_palette: Option<TonalPalette>,
    ) -> DynamicScheme {
        assert!(
            !source_color_hct_list.is_empty(),
            "sourceColorHctList cannot be empty"
        );
        let source_color_hct = source_color_hct_list[0];
        DynamicScheme {
            source_color_argb: source_color_hct.to_int(),
            source_color_hct,
            source_color_hct_list,
            variant,
            is_dark,
            platform,
            contrast_level,
            spec_version: Self::maybe_fallback_spec_version(spec_version, variant, platform),
            primary_palette,
            secondary_palette,
            tertiary_palette,
            neutral_palette,
            neutral_variant_palette,
            error_palette: error_palette
                .unwrap_or_else(|| TonalPalette::from_hue_and_chroma(25.0, 84.0)),
        }
    }

    /// Returns the spec version to use for the given variant. If the variant
    /// is not supported by the given spec version, the fallback spec version
    /// is returned. (Java `DynamicScheme.maybeFallbackSpecVersion`.)
    pub fn maybe_fallback_spec_version(
        spec_version: SpecVersion,
        variant: Variant,
        platform: Platform,
    ) -> SpecVersion {
        if variant == Variant::Cmf {
            return spec_version;
        }
        if matches!(
            variant,
            Variant::Expressive | Variant::Vibrant | Variant::TonalSpot | Variant::Neutral
        ) || (platform == Platform::Watch && variant == Variant::Content)
        {
            return if spec_version == SpecVersion::Spec2026 {
                SpecVersion::Spec2025
            } else {
                spec_version
            };
        }
        SpecVersion::Spec2021
    }

    /// Java `DynamicScheme.from(other, isDark, contrastLevel)`: a copy of
    /// this scheme with a different mode and contrast level (same seeds,
    /// variant, platform, effective spec version and palettes).
    pub fn with_mode(&self, is_dark: bool, contrast_level: f64) -> DynamicScheme {
        DynamicScheme {
            source_color_argb: self.source_color_argb,
            source_color_hct: self.source_color_hct,
            source_color_hct_list: self.source_color_hct_list.clone(),
            variant: self.variant,
            is_dark,
            platform: self.platform,
            contrast_level,
            spec_version: self.spec_version,
            primary_palette: self.primary_palette.clone(),
            secondary_palette: self.secondary_palette.clone(),
            tertiary_palette: self.tertiary_palette.clone(),
            neutral_palette: self.neutral_palette.clone(),
            neutral_variant_palette: self.neutral_variant_palette.clone(),
            error_palette: self.error_palette.clone(),
        }
    }

    /// Builds a scheme of the given variant from a seed list, mirroring the
    /// Java `scheme/Scheme*` constructors: the palettes are built with the
    /// *requested* spec version's palette getters, then passed to
    /// [`DynamicScheme::new`] (which applies the effective-spec fallback).
    fn with_variant(
        variant: Variant,
        source_color_hct_list: &[Hct],
        is_dark: bool,
        contrast_level: f64,
        spec_version: SpecVersion,
        platform: Platform,
    ) -> DynamicScheme {
        assert!(
            !source_color_hct_list.is_empty(),
            "sourceColorHctList cannot be empty"
        );
        let source = source_color_hct_list[0];
        let primary_palette = get_primary_palette(
            spec_version,
            variant,
            &source,
            is_dark,
            platform,
            contrast_level,
        );
        let secondary_palette = get_secondary_palette(
            spec_version,
            variant,
            &source,
            is_dark,
            platform,
            contrast_level,
        );
        // SchemeContent uses the second seed's hue/chroma for the tertiary
        // palette on WATCH when the two seeds differ.
        let tertiary_palette = if variant == Variant::Content
            && source_color_hct_list.len() > 1
            && platform == Platform::Watch
            && source_color_hct_list[0].to_int() != source_color_hct_list[1].to_int()
        {
            TonalPalette::from_hue_and_chroma(
                source_color_hct_list[1].hue(),
                source_color_hct_list[1].chroma(),
            )
        } else {
            get_tertiary_palette(
                spec_version,
                variant,
                &source,
                is_dark,
                platform,
                contrast_level,
            )
        };
        let neutral_palette = get_neutral_palette(
            spec_version,
            variant,
            &source,
            is_dark,
            platform,
            contrast_level,
        );
        let neutral_variant_palette = get_neutral_variant_palette(
            spec_version,
            variant,
            &source,
            is_dark,
            platform,
            contrast_level,
        );
        let error_palette = get_error_palette(
            spec_version,
            variant,
            &source,
            is_dark,
            platform,
            contrast_level,
        );
        DynamicScheme::new(
            source_color_hct_list.to_vec(),
            variant,
            is_dark,
            contrast_level,
            platform,
            spec_version,
            primary_palette,
            secondary_palette,
            tertiary_palette,
            neutral_palette,
            neutral_variant_palette,
            error_palette,
        )
    }

    /// `scheme/SchemeTonalSpot.java`.
    pub fn tonal_spot(
        source_color_hct_list: &[Hct],
        is_dark: bool,
        contrast_level: f64,
        spec_version: SpecVersion,
        platform: Platform,
    ) -> DynamicScheme {
        Self::with_variant(
            Variant::TonalSpot,
            source_color_hct_list,
            is_dark,
            contrast_level,
            spec_version,
            platform,
        )
    }

    /// `scheme/SchemeNeutral.java`.
    pub fn neutral(
        source_color_hct_list: &[Hct],
        is_dark: bool,
        contrast_level: f64,
        spec_version: SpecVersion,
        platform: Platform,
    ) -> DynamicScheme {
        Self::with_variant(
            Variant::Neutral,
            source_color_hct_list,
            is_dark,
            contrast_level,
            spec_version,
            platform,
        )
    }

    /// `scheme/SchemeVibrant.java`.
    pub fn vibrant(
        source_color_hct_list: &[Hct],
        is_dark: bool,
        contrast_level: f64,
        spec_version: SpecVersion,
        platform: Platform,
    ) -> DynamicScheme {
        Self::with_variant(
            Variant::Vibrant,
            source_color_hct_list,
            is_dark,
            contrast_level,
            spec_version,
            platform,
        )
    }

    /// `scheme/SchemeExpressive.java`.
    pub fn expressive(
        source_color_hct_list: &[Hct],
        is_dark: bool,
        contrast_level: f64,
        spec_version: SpecVersion,
        platform: Platform,
    ) -> DynamicScheme {
        Self::with_variant(
            Variant::Expressive,
            source_color_hct_list,
            is_dark,
            contrast_level,
            spec_version,
            platform,
        )
    }

    /// `scheme/SchemeFidelity.java`.
    pub fn fidelity(
        source_color_hct_list: &[Hct],
        is_dark: bool,
        contrast_level: f64,
        spec_version: SpecVersion,
        platform: Platform,
    ) -> DynamicScheme {
        Self::with_variant(
            Variant::Fidelity,
            source_color_hct_list,
            is_dark,
            contrast_level,
            spec_version,
            platform,
        )
    }

    /// `scheme/SchemeContent.java`.
    pub fn content(
        source_color_hct_list: &[Hct],
        is_dark: bool,
        contrast_level: f64,
        spec_version: SpecVersion,
        platform: Platform,
    ) -> DynamicScheme {
        Self::with_variant(
            Variant::Content,
            source_color_hct_list,
            is_dark,
            contrast_level,
            spec_version,
            platform,
        )
    }

    /// `scheme/SchemeRainbow.java`.
    pub fn rainbow(
        source_color_hct_list: &[Hct],
        is_dark: bool,
        contrast_level: f64,
        spec_version: SpecVersion,
        platform: Platform,
    ) -> DynamicScheme {
        Self::with_variant(
            Variant::Rainbow,
            source_color_hct_list,
            is_dark,
            contrast_level,
            spec_version,
            platform,
        )
    }

    /// `scheme/SchemeFruitSalad.java`.
    pub fn fruit_salad(
        source_color_hct_list: &[Hct],
        is_dark: bool,
        contrast_level: f64,
        spec_version: SpecVersion,
        platform: Platform,
    ) -> DynamicScheme {
        Self::with_variant(
            Variant::FruitSalad,
            source_color_hct_list,
            is_dark,
            contrast_level,
            spec_version,
            platform,
        )
    }

    /// `scheme/SchemeMonochrome.java`.
    pub fn monochrome(
        source_color_hct_list: &[Hct],
        is_dark: bool,
        contrast_level: f64,
        spec_version: SpecVersion,
        platform: Platform,
    ) -> DynamicScheme {
        Self::with_variant(
            Variant::Monochrome,
            source_color_hct_list,
            is_dark,
            contrast_level,
            spec_version,
            platform,
        )
    }

    /// Returns a new hue based on a piecewise function and input color hue.
    /// (Java `DynamicScheme.getPiecewiseValue`.)
    ///
    /// * `hue_breakpoints`: the breakpoints, in sorted order. No default lower
    ///   or upper bounds are assumed.
    /// * `hues`: the hues that should be applied when the source color's hue
    ///   is >= the same index in `hue_breakpoints`, and < the hue at the next
    ///   index. Otherwise, the source color's hue is returned.
    pub fn get_piecewise_value(
        source_color_hct: &Hct,
        hue_breakpoints: &[f64],
        hues: &[f64],
    ) -> f64 {
        let size = (hue_breakpoints.len() - 1).min(hues.len());
        let source_hue = source_color_hct.hue();
        for i in 0..size {
            if source_hue >= hue_breakpoints[i] && source_hue < hue_breakpoints[i + 1] {
                return MathUtils::sanitize_degrees_double(hues[i]);
            }
        }
        // No condition matched, return the source value.
        source_hue
    }

    /// Returns a shifted hue based on a piecewise function and input color
    /// hue. (Java `DynamicScheme.getRotatedHue`.)
    pub fn get_rotated_hue(
        source_color_hct: &Hct,
        hue_breakpoints: &[f64],
        rotations: &[f64],
    ) -> f64 {
        let mut rotation = Self::get_piecewise_value(source_color_hct, hue_breakpoints, rotations);
        if (hue_breakpoints.len() - 1).min(rotations.len()) == 0 {
            // No condition matched, return the source hue.
            rotation = 0.0;
        }
        MathUtils::sanitize_degrees_double(source_color_hct.hue() + rotation)
    }

    /// Resolves a role to its ARGB color against this scheme (Java
    /// `DynamicColor.getArgb(scheme)`).
    pub fn role_argb(&self, role: Role) -> u32 {
        self.role_hct(role).to_int()
    }

    /// Resolves a role to its HCT color against this scheme (Java
    /// `DynamicColor.getHct(scheme)`), dispatching on the *effective* spec
    /// version.
    ///
    /// # Panics
    ///
    /// Panics if the effective spec version is SPEC_2026 (not ported).
    pub fn role_hct(&self, role: Role) -> Hct {
        match self.spec_version {
            SpecVersion::Spec2021 => get_hct_2021(self, role),
            SpecVersion::Spec2025 => get_hct_2025(self, role),
            SpecVersion::Spec2026 => {
                panic!("SPEC_2026 is not supported by this port (Metrolist uses SPEC_2025)")
            }
        }
    }

    /// Resolves a role to its tone against this scheme (Java
    /// `DynamicColor.getTone(scheme)`), dispatching on the *effective* spec
    /// version.
    ///
    /// # Panics
    ///
    /// Panics if the effective spec version is SPEC_2026 (not ported).
    pub fn role_tone(&self, role: Role) -> f64 {
        get_tone(self, role)
    }
}

/// Dispatching full tone resolution (Java `ColorSpecs.get(scheme.specVersion)
/// .getTone(scheme, color)`).
fn get_tone(scheme: &DynamicScheme, role: Role) -> f64 {
    match scheme.spec_version {
        SpecVersion::Spec2021 => get_tone_2021(scheme, role),
        SpecVersion::Spec2025 => get_tone_2025(scheme, role),
        SpecVersion::Spec2026 => {
            panic!("SPEC_2026 is not supported by this port (Metrolist uses SPEC_2025)")
        }
    }
}

////////////////////////////////////////////////////////////////
// Scheme Palettes (ColorSpec.getPrimaryPalette etc.)         //
////////////////////////////////////////////////////////////////

/// `ColorSpecs.get(specVersion)` dispatch for the palette getters: the
/// *requested* spec version selects the implementation (Java `ColorSpecs`).
///
/// # Panics
///
/// Panics for [`SpecVersion::Spec2026`] (not ported) and for
/// [`Variant::Cmf`] (unsupported, like the Java `IllegalArgumentException`).
macro_rules! dispatch_spec {
    ($spec:expr, $f2021:expr, $f2025:expr) => {
        match $spec {
            SpecVersion::Spec2021 => $f2021,
            SpecVersion::Spec2025 => $f2025,
            SpecVersion::Spec2026 => {
                panic!("SPEC_2026 is not supported by this port (Metrolist uses SPEC_2025)")
            }
        }
    };
}

/// Java `ColorSpec2021.getPrimaryPalette`.
fn primary_palette_2021(
    variant: Variant,
    source: &Hct,
    _is_dark: bool,
    _platform: Platform,
    _contrast_level: f64,
) -> TonalPalette {
    let hue = source.hue();
    let chroma = source.chroma();
    match variant {
        Variant::Content | Variant::Fidelity => TonalPalette::from_hue_and_chroma(hue, chroma),
        Variant::FruitSalad => {
            TonalPalette::from_hue_and_chroma(MathUtils::sanitize_degrees_double(hue - 50.0), 48.0)
        }
        Variant::Monochrome => TonalPalette::from_hue_and_chroma(hue, 0.0),
        Variant::Neutral => TonalPalette::from_hue_and_chroma(hue, 12.0),
        Variant::Rainbow => TonalPalette::from_hue_and_chroma(hue, 48.0),
        Variant::TonalSpot => TonalPalette::from_hue_and_chroma(hue, 36.0),
        Variant::Expressive => {
            TonalPalette::from_hue_and_chroma(MathUtils::sanitize_degrees_double(hue + 240.0), 40.0)
        }
        Variant::Vibrant => TonalPalette::from_hue_and_chroma(hue, 200.0),
        Variant::Cmf => panic!("{variant:?} variant is not supported in current spec."),
    }
}

/// Java `ColorSpec2025.getPrimaryPalette` (falls back to the 2021
/// implementation for unlisted variants).
fn primary_palette_2025(
    variant: Variant,
    source: &Hct,
    is_dark: bool,
    platform: Platform,
    contrast_level: f64,
) -> TonalPalette {
    let hue = source.hue();
    match variant {
        Variant::Neutral => TonalPalette::from_hue_and_chroma(
            hue,
            if platform == Platform::Phone {
                if Hct::is_blue(hue) {
                    12.0
                } else {
                    8.0
                }
            } else if is_watch_blue_hue(source) {
                16.0
            } else {
                12.0
            },
        ),
        Variant::TonalSpot => TonalPalette::from_hue_and_chroma(
            hue,
            if platform == Platform::Phone && is_dark {
                26.0
            } else {
                32.0
            },
        ),
        Variant::Expressive => TonalPalette::from_hue_and_chroma(
            hue,
            if platform == Platform::Phone {
                if is_dark {
                    36.0
                } else {
                    48.0
                }
            } else {
                40.0
            },
        ),
        Variant::Vibrant => TonalPalette::from_hue_and_chroma(
            hue,
            if platform == Platform::Phone {
                74.0
            } else {
                48.0
            },
        ),
        Variant::Content if platform == Platform::Watch => {
            TonalPalette::from_hue_and_chroma(hue, source.chroma())
        }
        _ => primary_palette_2021(variant, source, is_dark, platform, contrast_level),
    }
}

/// Java `ColorSpec.getPrimaryPalette` (dispatching on the requested spec).
fn get_primary_palette(
    spec_version: SpecVersion,
    variant: Variant,
    source: &Hct,
    is_dark: bool,
    platform: Platform,
    contrast_level: f64,
) -> TonalPalette {
    dispatch_spec!(
        spec_version,
        primary_palette_2021(variant, source, is_dark, platform, contrast_level),
        primary_palette_2025(variant, source, is_dark, platform, contrast_level)
    )
}

/// Java `ColorSpec2021.getSecondaryPalette`.
fn secondary_palette_2021(
    variant: Variant,
    source: &Hct,
    _is_dark: bool,
    _platform: Platform,
    _contrast_level: f64,
) -> TonalPalette {
    let hue = source.hue();
    let chroma = source.chroma();
    match variant {
        Variant::Content | Variant::Fidelity => {
            TonalPalette::from_hue_and_chroma(hue, java_max(chroma - 32.0, chroma * 0.5))
        }
        Variant::FruitSalad => {
            TonalPalette::from_hue_and_chroma(MathUtils::sanitize_degrees_double(hue - 50.0), 36.0)
        }
        Variant::Monochrome => TonalPalette::from_hue_and_chroma(hue, 0.0),
        Variant::Neutral => TonalPalette::from_hue_and_chroma(hue, 8.0),
        Variant::Rainbow => TonalPalette::from_hue_and_chroma(hue, 16.0),
        Variant::TonalSpot => TonalPalette::from_hue_and_chroma(hue, 16.0),
        Variant::Expressive => TonalPalette::from_hue_and_chroma(
            DynamicScheme::get_rotated_hue(
                source,
                &[0.0, 21.0, 51.0, 121.0, 151.0, 191.0, 271.0, 321.0, 360.0],
                &[45.0, 95.0, 45.0, 20.0, 45.0, 90.0, 45.0, 45.0, 45.0],
            ),
            24.0,
        ),
        Variant::Vibrant => TonalPalette::from_hue_and_chroma(
            DynamicScheme::get_rotated_hue(
                source,
                &[0.0, 41.0, 61.0, 101.0, 131.0, 181.0, 251.0, 301.0, 360.0],
                &[18.0, 15.0, 10.0, 12.0, 15.0, 18.0, 15.0, 12.0, 12.0],
            ),
            24.0,
        ),
        Variant::Cmf => panic!("{variant:?} variant is not supported in current spec."),
    }
}

/// Java `ColorSpec2025.getSecondaryPalette`.
fn secondary_palette_2025(
    variant: Variant,
    source: &Hct,
    is_dark: bool,
    platform: Platform,
    contrast_level: f64,
) -> TonalPalette {
    let hue = source.hue();
    match variant {
        Variant::Neutral => TonalPalette::from_hue_and_chroma(
            hue,
            if platform == Platform::Phone {
                if Hct::is_blue(hue) {
                    6.0
                } else {
                    4.0
                }
            } else if is_watch_blue_hue(source) {
                10.0
            } else {
                6.0
            },
        ),
        Variant::TonalSpot => TonalPalette::from_hue_and_chroma(hue, 16.0),
        Variant::Expressive => {
            let rotated = if platform == Platform::Watch {
                DynamicScheme::get_rotated_hue(
                    source,
                    &[0.0, 21.0, 51.0, 121.0, 151.0, 191.0, 271.0, 321.0, 360.0],
                    &[
                        204.0, 175.0, 155.0, 150.0, 204.0, 260.0, 204.0, 204.0, 204.0,
                    ],
                )
            } else {
                DynamicScheme::get_rotated_hue(
                    source,
                    &[0.0, 105.0, 140.0, 204.0, 253.0, 278.0, 300.0, 333.0, 360.0],
                    &[-160.0, 155.0, -100.0, 96.0, -96.0, -156.0, -165.0, -160.0],
                )
            };
            TonalPalette::from_hue_and_chroma(
                rotated,
                if platform == Platform::Phone {
                    if is_dark {
                        16.0
                    } else {
                        24.0
                    }
                } else {
                    24.0
                },
            )
        }
        Variant::Vibrant => {
            let rotated = if platform == Platform::Watch {
                DynamicScheme::get_rotated_hue(
                    source,
                    &[0.0, 41.0, 61.0, 101.0, 131.0, 181.0, 251.0, 301.0, 360.0],
                    &[-14.0, 0.0, 355.0, 357.0, 0.0, 3.0, 10.0, 331.0, 331.0],
                )
            } else {
                DynamicScheme::get_rotated_hue(
                    source,
                    &[0.0, 38.0, 105.0, 140.0, 333.0, 360.0],
                    &[-14.0, 10.0, -14.0, 10.0, -14.0],
                )
            };
            TonalPalette::from_hue_and_chroma(
                rotated,
                if platform == Platform::Phone {
                    56.0
                } else {
                    36.0
                },
            )
        }
        Variant::Content if platform == Platform::Watch => TonalPalette::from_hue_and_chroma(
            hue,
            MathUtils::clamp_double(16.0, 36.0, source.chroma() * 0.5),
        ),
        _ => secondary_palette_2021(variant, source, is_dark, platform, contrast_level),
    }
}

/// Java `ColorSpec.getSecondaryPalette`.
fn get_secondary_palette(
    spec_version: SpecVersion,
    variant: Variant,
    source: &Hct,
    is_dark: bool,
    platform: Platform,
    contrast_level: f64,
) -> TonalPalette {
    dispatch_spec!(
        spec_version,
        secondary_palette_2021(variant, source, is_dark, platform, contrast_level),
        secondary_palette_2025(variant, source, is_dark, platform, contrast_level)
    )
}

/// Java `ColorSpec2021.getTertiaryPalette`.
fn tertiary_palette_2021(
    variant: Variant,
    source: &Hct,
    _is_dark: bool,
    _platform: Platform,
    _contrast_level: f64,
) -> TonalPalette {
    let hue = source.hue();
    match variant {
        Variant::Content => TonalPalette::from_hct(&DislikeAnalyzer::fix_if_disliked(
            TemperatureCache::new(source).get_analogous_colors(3, 6)[2],
        )),
        Variant::Fidelity => TonalPalette::from_hct(&DislikeAnalyzer::fix_if_disliked(
            TemperatureCache::new(source).get_complement(),
        )),
        Variant::FruitSalad => TonalPalette::from_hue_and_chroma(hue, 36.0),
        Variant::Monochrome => TonalPalette::from_hue_and_chroma(hue, 0.0),
        Variant::Neutral => TonalPalette::from_hue_and_chroma(hue, 16.0),
        Variant::Rainbow | Variant::TonalSpot => {
            TonalPalette::from_hue_and_chroma(MathUtils::sanitize_degrees_double(hue + 60.0), 24.0)
        }
        Variant::Expressive => TonalPalette::from_hue_and_chroma(
            DynamicScheme::get_rotated_hue(
                source,
                &[0.0, 21.0, 51.0, 121.0, 151.0, 191.0, 271.0, 321.0, 360.0],
                &[120.0, 120.0, 20.0, 45.0, 20.0, 15.0, 20.0, 120.0, 120.0],
            ),
            32.0,
        ),
        Variant::Vibrant => TonalPalette::from_hue_and_chroma(
            DynamicScheme::get_rotated_hue(
                source,
                &[0.0, 41.0, 61.0, 101.0, 131.0, 181.0, 251.0, 301.0, 360.0],
                &[35.0, 30.0, 20.0, 25.0, 30.0, 35.0, 30.0, 25.0, 25.0],
            ),
            32.0,
        ),
        Variant::Cmf => panic!("{variant:?} variant is not supported in current spec."),
    }
}

/// Java `ColorSpec2025.getTertiaryPalette`.
fn tertiary_palette_2025(
    variant: Variant,
    source: &Hct,
    is_dark: bool,
    platform: Platform,
    contrast_level: f64,
) -> TonalPalette {
    match variant {
        Variant::Neutral => {
            let rotated = if platform == Platform::Watch {
                DynamicScheme::get_rotated_hue(
                    source,
                    &[0.0, 41.0, 61.0, 101.0, 131.0, 181.0, 250.0, 270.0, 360.0],
                    &[25.0, 25.0, 26.0, 25.0, -39.0, 25.0, 28.0, 25.0, 25.0],
                )
            } else {
                DynamicScheme::get_rotated_hue(
                    source,
                    &[0.0, 38.0, 105.0, 161.0, 204.0, 278.0, 333.0, 360.0],
                    &[-32.0, 26.0, 10.0, -39.0, 24.0, -15.0, -32.0],
                )
            };
            TonalPalette::from_hue_and_chroma(
                rotated,
                if platform == Platform::Phone {
                    20.0
                } else {
                    36.0
                },
            )
        }
        Variant::TonalSpot => {
            let rotated = if platform == Platform::Watch {
                DynamicScheme::get_rotated_hue(
                    source,
                    &[0.0, 40.0, 101.0, 210.0, 301.0, 360.0],
                    &[-32.0, 32.0, -32.0, 32.0, -32.0, -32.0],
                )
            } else {
                DynamicScheme::get_rotated_hue(
                    source,
                    &[0.0, 20.0, 71.0, 161.0, 333.0, 360.0],
                    &[-40.0, 48.0, -32.0, 40.0, -32.0],
                )
            };
            TonalPalette::from_hue_and_chroma(
                rotated,
                if platform == Platform::Phone {
                    28.0
                } else {
                    32.0
                },
            )
        }
        Variant::Expressive => {
            let rotated = if platform == Platform::Watch {
                DynamicScheme::get_rotated_hue(
                    source,
                    &[0.0, 21.0, 51.0, 121.0, 151.0, 191.0, 271.0, 321.0, 360.0],
                    &[
                        200.0, 200.0, 160.0, 169.0, 200.0, 220.0, 200.0, 200.0, 200.0,
                    ],
                )
            } else {
                DynamicScheme::get_rotated_hue(
                    source,
                    &[0.0, 105.0, 140.0, 204.0, 253.0, 278.0, 300.0, 333.0, 360.0],
                    &[-165.0, 160.0, -105.0, 101.0, -101.0, -160.0, -170.0, -165.0],
                )
            };
            TonalPalette::from_hue_and_chroma(rotated, 48.0)
        }
        Variant::Vibrant => {
            let rotated = if platform == Platform::Watch {
                DynamicScheme::get_rotated_hue(
                    source,
                    &[0.0, 41.0, 61.0, 101.0, 131.0, 181.0, 251.0, 301.0, 360.0],
                    &[-72.0, 55.0, 45.0, 50.0, 55.0, 50.0, 62.0, 303.0, 303.0],
                )
            } else {
                DynamicScheme::get_rotated_hue(
                    source,
                    &[0.0, 38.0, 71.0, 105.0, 140.0, 161.0, 253.0, 333.0, 360.0],
                    &[-72.0, 35.0, 24.0, -24.0, 62.0, 50.0, 62.0, -72.0],
                )
            };
            TonalPalette::from_hue_and_chroma(
                rotated,
                if platform == Platform::Phone {
                    56.0
                } else {
                    48.0
                },
            )
        }
        Variant::Content if platform == Platform::Watch => TonalPalette::from_hue_and_chroma(
            DynamicScheme::get_rotated_hue(
                source,
                &[0.0, 40.0, 101.0, 210.0, 301.0, 360.0],
                &[-32.0, 32.0, -32.0, 32.0, -32.0, -32.0],
            ),
            source.chroma(),
        ),
        _ => tertiary_palette_2021(variant, source, is_dark, platform, contrast_level),
    }
}

/// Java `ColorSpec.getTertiaryPalette`.
fn get_tertiary_palette(
    spec_version: SpecVersion,
    variant: Variant,
    source: &Hct,
    is_dark: bool,
    platform: Platform,
    contrast_level: f64,
) -> TonalPalette {
    dispatch_spec!(
        spec_version,
        tertiary_palette_2021(variant, source, is_dark, platform, contrast_level),
        tertiary_palette_2025(variant, source, is_dark, platform, contrast_level)
    )
}

/// Java `ColorSpec2021.getNeutralPalette`.
fn neutral_palette_2021(
    variant: Variant,
    source: &Hct,
    _is_dark: bool,
    _platform: Platform,
    _contrast_level: f64,
) -> TonalPalette {
    let hue = source.hue();
    let chroma = source.chroma();
    match variant {
        Variant::Content | Variant::Fidelity => {
            TonalPalette::from_hue_and_chroma(hue, chroma / 8.0)
        }
        Variant::FruitSalad => TonalPalette::from_hue_and_chroma(hue, 10.0),
        Variant::Monochrome => TonalPalette::from_hue_and_chroma(hue, 0.0),
        Variant::Neutral => TonalPalette::from_hue_and_chroma(hue, 2.0),
        Variant::Rainbow => TonalPalette::from_hue_and_chroma(hue, 0.0),
        Variant::TonalSpot => TonalPalette::from_hue_and_chroma(hue, 6.0),
        Variant::Expressive => {
            TonalPalette::from_hue_and_chroma(MathUtils::sanitize_degrees_double(hue + 15.0), 8.0)
        }
        Variant::Vibrant => TonalPalette::from_hue_and_chroma(hue, 10.0),
        Variant::Cmf => panic!("{variant:?} variant is not supported in current spec."),
    }
}

/// Java `ColorSpec2025.getNeutralPalette`.
fn neutral_palette_2025(
    variant: Variant,
    source: &Hct,
    is_dark: bool,
    platform: Platform,
    contrast_level: f64,
) -> TonalPalette {
    let hue = source.hue();
    match variant {
        Variant::Neutral => TonalPalette::from_hue_and_chroma(
            hue,
            if platform == Platform::Phone {
                1.4
            } else {
                6.0
            },
        ),
        Variant::TonalSpot => TonalPalette::from_hue_and_chroma(
            hue,
            if platform == Platform::Phone {
                5.0
            } else {
                10.0
            },
        ),
        Variant::Expressive => TonalPalette::from_hue_and_chroma(
            expressive_neutral_hue(source, platform),
            expressive_neutral_chroma(source, is_dark, platform),
        ),
        Variant::Vibrant => TonalPalette::from_hue_and_chroma(
            vibrant_neutral_hue(source, platform),
            vibrant_neutral_chroma(source, platform),
        ),
        Variant::Content if platform == Platform::Watch => TonalPalette::from_hue_and_chroma(
            hue,
            MathUtils::clamp_double(6.0, 20.0, source.chroma() * 0.333),
        ),
        _ => neutral_palette_2021(variant, source, is_dark, platform, contrast_level),
    }
}

/// Java `ColorSpec.getNeutralPalette`.
fn get_neutral_palette(
    spec_version: SpecVersion,
    variant: Variant,
    source: &Hct,
    is_dark: bool,
    platform: Platform,
    contrast_level: f64,
) -> TonalPalette {
    dispatch_spec!(
        spec_version,
        neutral_palette_2021(variant, source, is_dark, platform, contrast_level),
        neutral_palette_2025(variant, source, is_dark, platform, contrast_level)
    )
}

/// Java `ColorSpec2021.getNeutralVariantPalette`.
fn neutral_variant_palette_2021(
    variant: Variant,
    source: &Hct,
    _is_dark: bool,
    _platform: Platform,
    _contrast_level: f64,
) -> TonalPalette {
    let hue = source.hue();
    let chroma = source.chroma();
    match variant {
        Variant::Content | Variant::Fidelity => {
            TonalPalette::from_hue_and_chroma(hue, (chroma / 8.0) + 4.0)
        }
        Variant::FruitSalad => TonalPalette::from_hue_and_chroma(hue, 16.0),
        Variant::Monochrome => TonalPalette::from_hue_and_chroma(hue, 0.0),
        Variant::Neutral => TonalPalette::from_hue_and_chroma(hue, 2.0),
        Variant::Rainbow => TonalPalette::from_hue_and_chroma(hue, 0.0),
        Variant::TonalSpot => TonalPalette::from_hue_and_chroma(hue, 8.0),
        Variant::Expressive => {
            TonalPalette::from_hue_and_chroma(MathUtils::sanitize_degrees_double(hue + 15.0), 12.0)
        }
        Variant::Vibrant => TonalPalette::from_hue_and_chroma(hue, 12.0),
        Variant::Cmf => panic!("{variant:?} variant is not supported in current spec."),
    }
}

/// Java `ColorSpec2025.getNeutralVariantPalette`.
fn neutral_variant_palette_2025(
    variant: Variant,
    source: &Hct,
    is_dark: bool,
    platform: Platform,
    contrast_level: f64,
) -> TonalPalette {
    let hue = source.hue();
    if platform == Platform::Watch {
        return match variant {
            Variant::Neutral
            | Variant::TonalSpot
            | Variant::Expressive
            | Variant::Vibrant
            | Variant::Content => {
                neutral_palette_2025(variant, source, is_dark, platform, contrast_level)
            }
            _ => neutral_variant_palette_2021(variant, source, is_dark, platform, contrast_level),
        };
    }
    match variant {
        Variant::Neutral => TonalPalette::from_hue_and_chroma(
            hue,
            (if platform == Platform::Phone {
                1.4
            } else {
                6.0
            }) * 2.2,
        ),
        Variant::TonalSpot => TonalPalette::from_hue_and_chroma(
            hue,
            (if platform == Platform::Phone {
                5.0
            } else {
                10.0
            }) * 1.7,
        ),
        Variant::Expressive => {
            let neutral_hue = expressive_neutral_hue(source, platform);
            let neutral_chroma = expressive_neutral_chroma(source, is_dark, platform);
            TonalPalette::from_hue_and_chroma(
                neutral_hue,
                neutral_chroma
                    * if (105.0..125.0).contains(&neutral_hue) {
                        1.6
                    } else {
                        2.3
                    },
            )
        }
        Variant::Vibrant => {
            let neutral_hue = vibrant_neutral_hue(source, platform);
            let neutral_chroma = vibrant_neutral_chroma(source, platform);
            TonalPalette::from_hue_and_chroma(neutral_hue, neutral_chroma * 1.29)
        }
        _ => neutral_variant_palette_2021(variant, source, is_dark, platform, contrast_level),
    }
}

/// Java `ColorSpec.getNeutralVariantPalette`.
fn get_neutral_variant_palette(
    spec_version: SpecVersion,
    variant: Variant,
    source: &Hct,
    is_dark: bool,
    platform: Platform,
    contrast_level: f64,
) -> TonalPalette {
    dispatch_spec!(
        spec_version,
        neutral_variant_palette_2021(variant, source, is_dark, platform, contrast_level),
        neutral_variant_palette_2025(variant, source, is_dark, platform, contrast_level)
    )
}

/// Java `ColorSpec2021.getErrorPalette` (empty for all supported variants).
fn error_palette_2021(
    variant: Variant,
    _source: &Hct,
    _is_dark: bool,
    _platform: Platform,
    _contrast_level: f64,
) -> Option<TonalPalette> {
    match variant {
        Variant::Content
        | Variant::Fidelity
        | Variant::FruitSalad
        | Variant::Monochrome
        | Variant::Neutral
        | Variant::Rainbow
        | Variant::TonalSpot
        | Variant::Expressive
        | Variant::Vibrant => None,
        Variant::Cmf => panic!("{variant:?} variant is not supported in current spec."),
    }
}

/// Java `ColorSpec2025.getErrorPalette`.
fn error_palette_2025(
    variant: Variant,
    source: &Hct,
    is_dark: bool,
    platform: Platform,
    contrast_level: f64,
) -> Option<TonalPalette> {
    let error_hue = DynamicScheme::get_piecewise_value(
        source,
        &[0.0, 3.0, 13.0, 23.0, 33.0, 43.0, 153.0, 273.0, 360.0],
        &[12.0, 22.0, 32.0, 12.0, 22.0, 32.0, 22.0, 12.0],
    );
    match variant {
        Variant::Neutral => Some(TonalPalette::from_hue_and_chroma(
            error_hue,
            if platform == Platform::Phone {
                50.0
            } else {
                40.0
            },
        )),
        Variant::TonalSpot => Some(TonalPalette::from_hue_and_chroma(
            error_hue,
            if platform == Platform::Phone {
                60.0
            } else {
                48.0
            },
        )),
        Variant::Expressive => Some(TonalPalette::from_hue_and_chroma(
            error_hue,
            if platform == Platform::Phone {
                64.0
            } else {
                48.0
            },
        )),
        Variant::Vibrant => Some(TonalPalette::from_hue_and_chroma(
            error_hue,
            if platform == Platform::Phone {
                80.0
            } else {
                48.0
            },
        )),
        Variant::Content if platform == Platform::Watch => Some(TonalPalette::from_hue_and_chroma(
            error_hue,
            java_max(40.0, source.chroma()),
        )),
        _ => error_palette_2021(variant, source, is_dark, platform, contrast_level),
    }
}

/// Java `ColorSpec.getErrorPalette`.
fn get_error_palette(
    spec_version: SpecVersion,
    variant: Variant,
    source: &Hct,
    is_dark: bool,
    platform: Platform,
    contrast_level: f64,
) -> Option<TonalPalette> {
    dispatch_spec!(
        spec_version,
        error_palette_2021(variant, source, is_dark, platform, contrast_level),
        error_palette_2025(variant, source, is_dark, platform, contrast_level)
    )
}

/// Java `ColorSpec2025.isWatchBlueHue`.
fn is_watch_blue_hue(source: &Hct) -> bool {
    (250.0..=270.0).contains(&source.hue())
}

/// Java `ColorSpec2025.getExpressiveNeutralHue`.
fn expressive_neutral_hue(source: &Hct, platform: Platform) -> f64 {
    if platform == Platform::Watch {
        DynamicScheme::get_rotated_hue(
            source,
            &[0.0, 21.0, 51.0, 121.0, 151.0, 191.0, 271.0, 321.0, 360.0],
            &[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0],
        )
    } else {
        DynamicScheme::get_rotated_hue(
            source,
            &[0.0, 71.0, 124.0, 253.0, 278.0, 300.0, 360.0],
            &[10.0, 0.0, 10.0, 0.0, 10.0, 0.0],
        )
    }
}

/// Java `ColorSpec2025.getExpressiveNeutralChroma`.
fn expressive_neutral_chroma(source: &Hct, is_dark: bool, platform: Platform) -> f64 {
    let neutral_hue = expressive_neutral_hue(source, platform);
    if platform == Platform::Phone {
        if is_dark {
            if Hct::is_yellow(neutral_hue) {
                6.0
            } else {
                14.0
            }
        } else {
            18.0
        }
    } else {
        12.0
    }
}

/// Java `ColorSpec2025.getVibrantNeutralHue`.
fn vibrant_neutral_hue(source: &Hct, platform: Platform) -> f64 {
    if platform == Platform::Watch {
        DynamicScheme::get_rotated_hue(
            source,
            &[0.0, 41.0, 61.0, 101.0, 131.0, 181.0, 251.0, 301.0, 360.0],
            &[-14.0, 0.0, 355.0, 357.0, 0.0, 3.0, 10.0, 331.0, 331.0],
        )
    } else {
        DynamicScheme::get_rotated_hue(
            source,
            &[0.0, 38.0, 105.0, 140.0, 333.0, 360.0],
            &[-14.0, 10.0, -14.0, 10.0, -14.0],
        )
    }
}

/// Java `ColorSpec2025.getVibrantNeutralChroma`.
fn vibrant_neutral_chroma(source: &Hct, platform: Platform) -> f64 {
    if platform == Platform::Phone || is_watch_blue_hue(source) {
        28.0
    } else {
        20.0
    }
}

////////////////////////////////////////////////////////////////
// Role field accessors (the ported DynamicColor object graph) //
////////////////////////////////////////////////////////////////

/// The four `*Dim` roles: `ColorSpec2021` returns `null` for them and
/// `ColorSpec2025` defines them as *fresh* colors without
/// `extendSpecVersion`, so they use their SPEC_2025 definition at every
/// effective spec version (the `ColorSpec2026` overrides are
/// `extendSpecVersion(SPEC_2026, ...)` wrappers that collapse onto the
/// SPEC_2025 definition for any effective spec < SPEC_2026).
fn is_dim_role(role: Role) -> bool {
    matches!(
        role,
        Role::PrimaryDim | Role::SecondaryDim | Role::TertiaryDim | Role::ErrorDim
    )
}

/// Whether `ColorSpec2025` overrides this role at all (i.e. the role has a
/// SPEC_2025 extension wrapped via `extendSpecVersion`). Roles not listed
/// here keep their SPEC_2021 definition at every spec version.
fn has_2025_extension(role: Role) -> bool {
    !matches!(
        role,
        Role::PrimaryPaletteKeyColor
            | Role::SecondaryPaletteKeyColor
            | Role::TertiaryPaletteKeyColor
            | Role::NeutralPaletteKeyColor
            | Role::NeutralVariantPaletteKeyColor
            | Role::ErrorPaletteKeyColor
            | Role::Shadow
            | Role::Scrim
    ) && !is_dim_role(role)
}

/// The per-field spec dispatch of Java's `Builder.extendSpecVersion`:
/// for spec >= SPEC_2025 the SPEC_2025 extension's field wins (even when the
/// extension leaves the field null); otherwise the SPEC_2021 base field.
/// The `*Dim` roles always use their (fresh) SPEC_2025 definition.
fn use_2025(scheme: &DynamicScheme, role: Role) -> bool {
    is_dim_role(role) || (has_2025_extension(role) && scheme.spec_version >= SpecVersion::Spec2025)
}

/// Java `ColorSpec2021.isFidelity`.
fn is_fidelity(scheme: &DynamicScheme) -> bool {
    matches!(scheme.variant, Variant::Fidelity | Variant::Content)
}

/// Java `ColorSpec2021.isMonochrome`.
fn is_monochrome(scheme: &DynamicScheme) -> bool {
    scheme.variant == Variant::Monochrome
}

/// Java `ColorSpec2021.highestSurface` (not overridden by the 2025/2026
/// specs): the background role used by many 2021 roles.
fn highest_surface(scheme: &DynamicScheme) -> Role {
    if scheme.is_dark {
        Role::SurfaceBright
    } else {
        Role::SurfaceDim
    }
}

/// The background lambda shared by most SPEC_2025 role extensions:
/// PHONE -> dark ? surfaceBright : surfaceDim; WATCH -> surfaceContainerHigh.
fn background_2025(scheme: &DynamicScheme) -> Role {
    if scheme.platform == Platform::Phone {
        if scheme.is_dark {
            Role::SurfaceBright
        } else {
            Role::SurfaceDim
        }
    } else {
        Role::SurfaceContainerHigh
    }
}

/// The chroma multiplier lambda shared by the SPEC_2025 `onSurface`,
/// `onSurfaceVariant`, `outline` and `outlineVariant` extensions (and,
/// via `toBuilder()` copies, `onBackground`).
fn neutral_chroma_multiplier_2025(scheme: &DynamicScheme) -> f64 {
    if scheme.platform == Platform::Phone {
        match scheme.variant {
            Variant::Neutral => 2.2,
            Variant::TonalSpot => 1.7,
            Variant::Expressive => {
                if Hct::is_yellow(scheme.neutral_palette.hue()) {
                    if scheme.is_dark {
                        3.0
                    } else {
                        2.3
                    }
                } else {
                    1.6
                }
            }
            _ => 1.0,
        }
    } else {
        1.0
    }
}

/// Whether the role's Java name ends with "_fixed_dim" (used by the SPEC_2025
/// tone algorithm's awkward-zone avoidance).
fn is_fixed_dim_role(role: Role) -> bool {
    matches!(
        role,
        Role::PrimaryFixedDim | Role::SecondaryFixedDim | Role::TertiaryFixedDim
    )
}

/// The palette of a role (Java `DynamicColor.palette`), with the per-spec
/// dispatch. All ported roles use one of the scheme's six palettes.
fn role_palette(scheme: &DynamicScheme, role: Role) -> &TonalPalette {
    match role {
        Role::PrimaryPaletteKeyColor
        | Role::Primary
        | Role::PrimaryDim
        | Role::OnPrimary
        | Role::PrimaryContainer
        | Role::OnPrimaryContainer
        | Role::InversePrimary
        | Role::PrimaryFixed
        | Role::PrimaryFixedDim
        | Role::OnPrimaryFixed
        | Role::OnPrimaryFixedVariant
        | Role::SurfaceTint => &scheme.primary_palette,
        Role::SecondaryPaletteKeyColor
        | Role::Secondary
        | Role::SecondaryDim
        | Role::OnSecondary
        | Role::SecondaryContainer
        | Role::OnSecondaryContainer
        | Role::SecondaryFixed
        | Role::SecondaryFixedDim
        | Role::OnSecondaryFixed
        | Role::OnSecondaryFixedVariant => &scheme.secondary_palette,
        Role::TertiaryPaletteKeyColor
        | Role::Tertiary
        | Role::TertiaryDim
        | Role::OnTertiary
        | Role::TertiaryContainer
        | Role::OnTertiaryContainer
        | Role::TertiaryFixed
        | Role::TertiaryFixedDim
        | Role::OnTertiaryFixed
        | Role::OnTertiaryFixedVariant => &scheme.tertiary_palette,
        Role::ErrorPaletteKeyColor
        | Role::Error
        | Role::ErrorDim
        | Role::OnError
        | Role::ErrorContainer
        | Role::OnErrorContainer => &scheme.error_palette,
        Role::NeutralPaletteKeyColor
        | Role::Background
        | Role::OnBackground
        | Role::Surface
        | Role::SurfaceDim
        | Role::SurfaceBright
        | Role::SurfaceContainerLowest
        | Role::SurfaceContainerLow
        | Role::SurfaceContainer
        | Role::SurfaceContainerHigh
        | Role::SurfaceContainerHighest
        | Role::OnSurface
        | Role::InverseSurface
        | Role::InverseOnSurface
        | Role::Shadow
        | Role::Scrim => &scheme.neutral_palette,
        Role::NeutralVariantPaletteKeyColor => &scheme.neutral_variant_palette,
        Role::SurfaceVariant => {
            if use_2025(scheme, role) {
                // SPEC_2025 remaps surfaceVariant to surfaceContainerHighest,
                // which uses the neutral palette.
                &scheme.neutral_palette
            } else {
                &scheme.neutral_variant_palette
            }
        }
        Role::OnSurfaceVariant | Role::Outline | Role::OutlineVariant => {
            if use_2025(scheme, role) && scheme.platform == Platform::Phone {
                &scheme.neutral_palette
            } else {
                &scheme.neutral_variant_palette
            }
        }
    }
}

/// Whether a role is a background (Java `DynamicColor.isBackground`). The
/// value is the same in the SPEC_2021 base and the SPEC_2025 extensions for
/// every ported role.
fn role_is_background(_scheme: &DynamicScheme, role: Role) -> bool {
    matches!(
        role,
        Role::Background
            | Role::Surface
            | Role::SurfaceDim
            | Role::SurfaceBright
            | Role::SurfaceContainerLowest
            | Role::SurfaceContainerLow
            | Role::SurfaceContainer
            | Role::SurfaceContainerHigh
            | Role::SurfaceContainerHighest
            | Role::SurfaceVariant
            | Role::InverseSurface
            | Role::SurfaceTint
            | Role::Primary
            | Role::PrimaryDim
            | Role::PrimaryContainer
            | Role::Secondary
            | Role::SecondaryDim
            | Role::SecondaryContainer
            | Role::Tertiary
            | Role::TertiaryDim
            | Role::TertiaryContainer
            | Role::Error
            | Role::ErrorDim
            | Role::ErrorContainer
            | Role::PrimaryFixed
            | Role::PrimaryFixedDim
            | Role::SecondaryFixed
            | Role::SecondaryFixedDim
            | Role::TertiaryFixed
            | Role::TertiaryFixedDim
    )
}

/// The background of a role (Java `DynamicColor.background`), with the
/// per-spec dispatch. `None` mirrors a null function or a function applying
/// to null.
fn role_background(scheme: &DynamicScheme, role: Role) -> Option<Role> {
    if use_2025(scheme, role) {
        match role {
            Role::OnBackground
            | Role::OnSurface
            | Role::OnSurfaceVariant
            | Role::Outline
            | Role::OutlineVariant
            | Role::SurfaceTint
            | Role::Primary
            | Role::PrimaryContainer
            | Role::Secondary
            | Role::SecondaryContainer
            | Role::Tertiary
            | Role::TertiaryContainer
            | Role::Error
            | Role::ErrorContainer
            | Role::PrimaryFixed
            | Role::SecondaryFixed
            | Role::TertiaryFixed => Some(background_2025(scheme)),
            Role::InverseOnSurface | Role::InversePrimary => Some(Role::InverseSurface),
            Role::PrimaryDim | Role::SecondaryDim | Role::TertiaryDim | Role::ErrorDim => {
                Some(Role::SurfaceContainerHigh)
            }
            Role::OnPrimary => Some(if scheme.platform == Platform::Phone {
                Role::Primary
            } else {
                Role::PrimaryDim
            }),
            Role::OnSecondary => Some(if scheme.platform == Platform::Phone {
                Role::Secondary
            } else {
                Role::SecondaryDim
            }),
            Role::OnTertiary => Some(if scheme.platform == Platform::Phone {
                Role::Tertiary
            } else {
                Role::TertiaryDim
            }),
            Role::OnError => Some(if scheme.platform == Platform::Phone {
                Role::Error
            } else {
                Role::ErrorDim
            }),
            Role::OnPrimaryContainer => Some(Role::PrimaryContainer),
            Role::OnSecondaryContainer => Some(Role::SecondaryContainer),
            Role::OnTertiaryContainer => Some(Role::TertiaryContainer),
            Role::OnErrorContainer => Some(Role::ErrorContainer),
            Role::PrimaryFixedDim | Role::SecondaryFixedDim | Role::TertiaryFixedDim => {
                if scheme.platform == Platform::Watch {
                    Some(Role::SurfaceContainerHigh)
                } else {
                    None
                }
            }
            Role::OnPrimaryFixed | Role::OnPrimaryFixedVariant => Some(Role::PrimaryFixedDim),
            Role::OnSecondaryFixed | Role::OnSecondaryFixedVariant => Some(Role::SecondaryFixedDim),
            Role::OnTertiaryFixed | Role::OnTertiaryFixedVariant => Some(Role::TertiaryFixedDim),
            _ => None,
        }
    } else {
        match role {
            Role::OnBackground => Some(Role::Background),
            Role::OnSurface
            | Role::OnSurfaceVariant
            | Role::Outline
            | Role::OutlineVariant
            | Role::Primary
            | Role::PrimaryContainer
            | Role::Secondary
            | Role::SecondaryContainer
            | Role::Tertiary
            | Role::TertiaryContainer
            | Role::Error
            | Role::ErrorContainer
            | Role::PrimaryFixed
            | Role::PrimaryFixedDim
            | Role::SecondaryFixed
            | Role::SecondaryFixedDim
            | Role::TertiaryFixed
            | Role::TertiaryFixedDim => Some(highest_surface(scheme)),
            Role::InverseOnSurface | Role::InversePrimary => Some(Role::InverseSurface),
            Role::OnPrimary => Some(Role::Primary),
            Role::OnPrimaryContainer => Some(Role::PrimaryContainer),
            Role::OnSecondary => Some(Role::Secondary),
            Role::OnSecondaryContainer => Some(Role::SecondaryContainer),
            Role::OnTertiary => Some(Role::Tertiary),
            Role::OnTertiaryContainer => Some(Role::TertiaryContainer),
            Role::OnError => Some(Role::Error),
            Role::OnErrorContainer => Some(Role::ErrorContainer),
            Role::OnPrimaryFixed | Role::OnPrimaryFixedVariant => Some(Role::PrimaryFixedDim),
            Role::OnSecondaryFixed | Role::OnSecondaryFixedVariant => Some(Role::SecondaryFixedDim),
            Role::OnTertiaryFixed | Role::OnTertiaryFixedVariant => Some(Role::TertiaryFixedDim),
            _ => None,
        }
    }
}

/// The second background of a role (Java `DynamicColor.secondBackground`).
fn role_second_background(scheme: &DynamicScheme, role: Role) -> Option<Role> {
    if use_2025(scheme, role) {
        match role {
            Role::OnPrimaryFixed | Role::OnPrimaryFixedVariant => {
                if scheme.platform == Platform::Watch {
                    Some(Role::PrimaryFixed)
                } else {
                    None
                }
            }
            Role::OnSecondaryFixed | Role::OnSecondaryFixedVariant => {
                if scheme.platform == Platform::Watch {
                    Some(Role::SecondaryFixed)
                } else {
                    None
                }
            }
            Role::OnTertiaryFixed | Role::OnTertiaryFixedVariant => {
                if scheme.platform == Platform::Watch {
                    Some(Role::TertiaryFixed)
                } else {
                    None
                }
            }
            _ => None,
        }
    } else {
        match role {
            Role::OnPrimaryFixed | Role::OnPrimaryFixedVariant => Some(Role::PrimaryFixed),
            Role::OnSecondaryFixed | Role::OnSecondaryFixedVariant => Some(Role::SecondaryFixed),
            Role::OnTertiaryFixed | Role::OnTertiaryFixedVariant => Some(Role::TertiaryFixed),
            _ => None,
        }
    }
}

/// Java `ColorSpec2025.getContrastCurve(double)`.
fn contrast_curve_for(default_contrast: f64) -> ContrastCurve {
    if default_contrast == 1.5 {
        ContrastCurve::new(1.5, 1.5, 3.0, 5.5)
    } else if default_contrast == 3.0 {
        ContrastCurve::new(3.0, 3.0, 4.5, 7.0)
    } else if default_contrast == 4.5 {
        ContrastCurve::new(4.5, 4.5, 7.0, 11.0)
    } else if default_contrast == 6.0 {
        ContrastCurve::new(6.0, 6.0, 7.0, 11.0)
    } else if default_contrast == 7.0 {
        ContrastCurve::new(7.0, 7.0, 11.0, 21.0)
    } else if default_contrast == 9.0 {
        ContrastCurve::new(9.0, 9.0, 11.0, 21.0)
    } else if default_contrast == 11.0 {
        ContrastCurve::new(11.0, 11.0, 21.0, 21.0)
    } else if default_contrast == 21.0 {
        ContrastCurve::new(21.0, 21.0, 21.0, 21.0)
    } else {
        // Shouldn't happen.
        ContrastCurve::new(default_contrast, default_contrast, 7.0, 21.0)
    }
}

/// The contrast curve of a role (Java `DynamicColor.contrastCurve`), with the
/// per-spec dispatch. `None` mirrors a null function or a function applying
/// to null (several SPEC_2025 extensions return null conditionally).
fn role_contrast_curve(scheme: &DynamicScheme, role: Role) -> Option<ContrastCurve> {
    let phone = scheme.platform == Platform::Phone;
    let watch = scheme.platform == Platform::Watch;
    if use_2025(scheme, role) {
        match role {
            // Copied from the onSurface SPEC_2025 extension via toBuilder().
            Role::OnBackground | Role::OnSurface => Some(if phone {
                if scheme.is_dark {
                    contrast_curve_for(11.0)
                } else {
                    contrast_curve_for(9.0)
                }
            } else {
                ContrastCurve::new(4.5, 9.0, 11.0, 21.0)
            }),
            Role::OnSurfaceVariant => Some(if phone {
                if scheme.is_dark {
                    contrast_curve_for(6.0)
                } else {
                    contrast_curve_for(4.5)
                }
            } else {
                ContrastCurve::new(3.0, 7.0, 7.0, 11.0)
            }),
            Role::InverseOnSurface => Some(contrast_curve_for(7.0)),
            Role::Outline => Some(if phone {
                contrast_curve_for(3.0)
            } else {
                ContrastCurve::new(1.5, 4.5, 4.5, 7.0)
            }),
            Role::OutlineVariant => Some(if phone {
                contrast_curve_for(1.5)
            } else {
                ContrastCurve::new(1.0, 3.0, 3.0, 4.5)
            }),
            // Copied from the primary SPEC_2025 extension via toBuilder().
            Role::SurfaceTint | Role::Primary | Role::Secondary | Role::Tertiary => {
                Some(if phone {
                    contrast_curve_for(4.5)
                } else {
                    contrast_curve_for(7.0)
                })
            }
            Role::PrimaryDim | Role::SecondaryDim | Role::TertiaryDim => Some(if watch {
                ContrastCurve::new(4.5, 4.5, 4.5, 4.5)
            } else {
                contrast_curve_for(4.5)
            }),
            Role::ErrorDim => Some(contrast_curve_for(4.5)),
            Role::OnPrimary | Role::OnSecondary | Role::OnTertiary => Some(if phone {
                contrast_curve_for(6.0)
            } else {
                contrast_curve_for(7.0)
            }),
            Role::OnError => Some(if phone {
                contrast_curve_for(6.0)
            } else {
                ContrastCurve::new(4.5, 7.0, 11.0, 21.0)
            }),
            Role::PrimaryContainer
            | Role::SecondaryContainer
            | Role::TertiaryContainer
            | Role::ErrorContainer => Some(if phone {
                if scheme.contrast_level > 0.0 {
                    contrast_curve_for(1.5)
                } else {
                    return None;
                }
            } else {
                ContrastCurve::new(1.0, 1.0, 3.0, 4.5)
            }),
            Role::OnPrimaryContainer | Role::OnSecondaryContainer | Role::OnTertiaryContainer => {
                Some(if phone {
                    contrast_curve_for(6.0)
                } else {
                    ContrastCurve::new(3.0, 7.0, 7.0, 11.0)
                })
            }
            Role::OnErrorContainer => Some(if phone {
                contrast_curve_for(4.5)
            } else {
                ContrastCurve::new(3.0, 7.0, 7.0, 11.0)
            }),
            Role::InversePrimary => Some(if phone {
                contrast_curve_for(6.0)
            } else {
                contrast_curve_for(7.0)
            }),
            Role::Error => Some(if phone {
                contrast_curve_for(4.5)
            } else {
                ContrastCurve::new(3.0, 7.0, 7.0, 7.0)
            }),
            Role::PrimaryFixed | Role::SecondaryFixed | Role::TertiaryFixed => Some(if phone {
                if scheme.contrast_level > 0.0 {
                    contrast_curve_for(1.5)
                } else {
                    return None;
                }
            } else {
                ContrastCurve::new(7.0, 7.0, 7.0, 7.0)
            }),
            Role::PrimaryFixedDim | Role::SecondaryFixedDim | Role::TertiaryFixedDim => {
                if watch {
                    Some(ContrastCurve::new(4.5, 4.5, 4.5, 4.5))
                } else {
                    None
                }
            }
            Role::OnPrimaryFixed | Role::OnSecondaryFixed | Role::OnTertiaryFixed => {
                Some(if watch {
                    ContrastCurve::new(4.5, 7.0, 11.0, 21.0)
                } else {
                    contrast_curve_for(7.0)
                })
            }
            Role::OnPrimaryFixedVariant
            | Role::OnSecondaryFixedVariant
            | Role::OnTertiaryFixedVariant => Some(if watch {
                ContrastCurve::new(3.0, 4.5, 7.0, 11.0)
            } else {
                contrast_curve_for(4.5)
            }),
            _ => None,
        }
    } else {
        match role {
            Role::OnBackground => Some(ContrastCurve::new(3.0, 3.0, 4.5, 7.0)),
            Role::OnSurface | Role::InverseOnSurface => {
                Some(ContrastCurve::new(4.5, 7.0, 11.0, 21.0))
            }
            Role::OnSurfaceVariant => Some(ContrastCurve::new(3.0, 4.5, 7.0, 11.0)),
            Role::Outline => Some(ContrastCurve::new(1.5, 3.0, 4.5, 7.0)),
            Role::OutlineVariant => Some(ContrastCurve::new(1.0, 1.0, 3.0, 4.5)),
            Role::Primary | Role::Secondary | Role::Tertiary | Role::Error => {
                Some(ContrastCurve::new(3.0, 4.5, 7.0, 7.0))
            }
            Role::OnPrimary | Role::OnSecondary | Role::OnTertiary | Role::OnError => {
                Some(ContrastCurve::new(4.5, 7.0, 11.0, 21.0))
            }
            Role::PrimaryContainer
            | Role::SecondaryContainer
            | Role::TertiaryContainer
            | Role::ErrorContainer => Some(ContrastCurve::new(1.0, 1.0, 3.0, 4.5)),
            Role::OnPrimaryContainer
            | Role::OnSecondaryContainer
            | Role::OnTertiaryContainer
            | Role::OnErrorContainer => Some(ContrastCurve::new(3.0, 4.5, 7.0, 11.0)),
            Role::InversePrimary => Some(ContrastCurve::new(3.0, 4.5, 7.0, 7.0)),
            Role::PrimaryFixed
            | Role::PrimaryFixedDim
            | Role::SecondaryFixed
            | Role::SecondaryFixedDim
            | Role::TertiaryFixed
            | Role::TertiaryFixedDim => Some(ContrastCurve::new(1.0, 1.0, 3.0, 4.5)),
            Role::OnPrimaryFixed | Role::OnSecondaryFixed | Role::OnTertiaryFixed => {
                Some(ContrastCurve::new(4.5, 7.0, 11.0, 21.0))
            }
            Role::OnPrimaryFixedVariant
            | Role::OnSecondaryFixedVariant
            | Role::OnTertiaryFixedVariant => Some(ContrastCurve::new(3.0, 4.5, 7.0, 11.0)),
            _ => None,
        }
    }
}

/// The tone delta pair of a role (Java `DynamicColor.toneDeltaPair`), with
/// the per-spec dispatch.
fn role_tone_delta_pair(scheme: &DynamicScheme, role: Role) -> Option<ToneDeltaPair> {
    let phone = scheme.platform == Platform::Phone;
    let watch = scheme.platform == Platform::Watch;
    if use_2025(scheme, role) {
        match role {
            // Copied from the primary SPEC_2025 extension via toBuilder().
            Role::SurfaceTint | Role::Primary => {
                if phone {
                    Some(ToneDeltaPair::with_constraint(
                        Role::PrimaryContainer,
                        Role::Primary,
                        5.0,
                        TonePolarity::RelativeLighter,
                        DeltaConstraint::Farther,
                    ))
                } else {
                    None
                }
            }
            Role::Secondary => {
                if phone {
                    Some(ToneDeltaPair::with_constraint(
                        Role::SecondaryContainer,
                        Role::Secondary,
                        5.0,
                        TonePolarity::RelativeLighter,
                        DeltaConstraint::Farther,
                    ))
                } else {
                    None
                }
            }
            Role::Tertiary => {
                if phone {
                    Some(ToneDeltaPair::with_constraint(
                        Role::TertiaryContainer,
                        Role::Tertiary,
                        5.0,
                        TonePolarity::RelativeLighter,
                        DeltaConstraint::Farther,
                    ))
                } else {
                    None
                }
            }
            Role::Error => {
                if phone {
                    Some(ToneDeltaPair::with_constraint(
                        Role::ErrorContainer,
                        Role::Error,
                        5.0,
                        TonePolarity::RelativeLighter,
                        DeltaConstraint::Farther,
                    ))
                } else {
                    None
                }
            }
            Role::PrimaryContainer => {
                if watch {
                    Some(ToneDeltaPair::with_constraint(
                        Role::PrimaryContainer,
                        Role::PrimaryDim,
                        10.0,
                        TonePolarity::Darker,
                        DeltaConstraint::Farther,
                    ))
                } else {
                    None
                }
            }
            Role::SecondaryContainer => {
                if watch {
                    Some(ToneDeltaPair::with_constraint(
                        Role::SecondaryContainer,
                        Role::SecondaryDim,
                        10.0,
                        TonePolarity::Darker,
                        DeltaConstraint::Farther,
                    ))
                } else {
                    None
                }
            }
            Role::ErrorContainer => {
                if watch {
                    Some(ToneDeltaPair::with_constraint(
                        Role::ErrorContainer,
                        Role::ErrorDim,
                        10.0,
                        TonePolarity::Darker,
                        DeltaConstraint::Farther,
                    ))
                } else {
                    None
                }
            }
            Role::PrimaryDim => {
                if watch {
                    None
                } else {
                    Some(ToneDeltaPair::with_constraint(
                        Role::PrimaryDim,
                        Role::Primary,
                        5.0,
                        TonePolarity::Darker,
                        DeltaConstraint::Farther,
                    ))
                }
            }
            Role::SecondaryDim => {
                if watch {
                    None
                } else {
                    Some(ToneDeltaPair::with_constraint(
                        Role::SecondaryDim,
                        Role::Secondary,
                        5.0,
                        TonePolarity::Darker,
                        DeltaConstraint::Farther,
                    ))
                }
            }
            Role::TertiaryDim => {
                if watch {
                    None
                } else {
                    Some(ToneDeltaPair::with_constraint(
                        Role::TertiaryDim,
                        Role::Tertiary,
                        5.0,
                        TonePolarity::Darker,
                        DeltaConstraint::Farther,
                    ))
                }
            }
            Role::ErrorDim => Some(ToneDeltaPair::with_constraint(
                Role::ErrorDim,
                Role::Error,
                5.0,
                TonePolarity::Darker,
                DeltaConstraint::Farther,
            )),
            Role::PrimaryFixedDim => {
                if watch {
                    None
                } else {
                    Some(ToneDeltaPair::with_constraint(
                        Role::PrimaryFixedDim,
                        Role::PrimaryFixed,
                        5.0,
                        TonePolarity::Darker,
                        DeltaConstraint::Exact,
                    ))
                }
            }
            Role::SecondaryFixedDim => {
                if watch {
                    None
                } else {
                    Some(ToneDeltaPair::with_constraint(
                        Role::SecondaryFixedDim,
                        Role::SecondaryFixed,
                        5.0,
                        TonePolarity::Darker,
                        DeltaConstraint::Exact,
                    ))
                }
            }
            Role::TertiaryFixedDim => {
                if watch {
                    None
                } else {
                    Some(ToneDeltaPair::with_constraint(
                        Role::TertiaryFixedDim,
                        Role::TertiaryFixed,
                        5.0,
                        TonePolarity::Darker,
                        DeltaConstraint::Exact,
                    ))
                }
            }
            _ => None,
        }
    } else {
        match role {
            Role::Primary | Role::PrimaryContainer => Some(ToneDeltaPair::new(
                Role::PrimaryContainer,
                Role::Primary,
                10.0,
                TonePolarity::Nearer,
                false,
            )),
            Role::Secondary | Role::SecondaryContainer => Some(ToneDeltaPair::new(
                Role::SecondaryContainer,
                Role::Secondary,
                10.0,
                TonePolarity::Nearer,
                false,
            )),
            Role::Tertiary | Role::TertiaryContainer => Some(ToneDeltaPair::new(
                Role::TertiaryContainer,
                Role::Tertiary,
                10.0,
                TonePolarity::Nearer,
                false,
            )),
            Role::Error | Role::ErrorContainer => Some(ToneDeltaPair::new(
                Role::ErrorContainer,
                Role::Error,
                10.0,
                TonePolarity::Nearer,
                false,
            )),
            Role::PrimaryFixed | Role::PrimaryFixedDim => Some(ToneDeltaPair::new(
                Role::PrimaryFixed,
                Role::PrimaryFixedDim,
                10.0,
                TonePolarity::Lighter,
                true,
            )),
            Role::SecondaryFixed | Role::SecondaryFixedDim => Some(ToneDeltaPair::new(
                Role::SecondaryFixed,
                Role::SecondaryFixedDim,
                10.0,
                TonePolarity::Lighter,
                true,
            )),
            Role::TertiaryFixed | Role::TertiaryFixedDim => Some(ToneDeltaPair::new(
                Role::TertiaryFixed,
                Role::TertiaryFixedDim,
                10.0,
                TonePolarity::Lighter,
                true,
            )),
            _ => None,
        }
    }
}

/// The chroma multiplier of a role (Java `DynamicColor.chromaMultiplier`),
/// with the per-spec dispatch. `1.0` mirrors a null function.
fn role_chroma_multiplier(scheme: &DynamicScheme, role: Role) -> f64 {
    if !use_2025(scheme, role) {
        return 1.0;
    }
    let phone = scheme.platform == Platform::Phone;
    let neutral_hue = scheme.neutral_palette.hue();
    let is_yellow = Hct::is_yellow(neutral_hue);
    match role {
        Role::SurfaceDim => {
            if !scheme.is_dark && phone {
                match scheme.variant {
                    Variant::Neutral => 2.5,
                    Variant::TonalSpot => 1.7,
                    Variant::Expressive => {
                        if is_yellow {
                            2.7
                        } else {
                            1.75
                        }
                    }
                    Variant::Vibrant => 1.36,
                    _ => 1.0,
                }
            } else {
                1.0
            }
        }
        Role::SurfaceBright => {
            if scheme.is_dark || !phone {
                match scheme.variant {
                    Variant::Neutral => 2.5,
                    Variant::TonalSpot => 1.7,
                    Variant::Expressive => {
                        if is_yellow {
                            2.7
                        } else {
                            1.75
                        }
                    }
                    Variant::Vibrant => 1.36,
                    _ => 1.0,
                }
            } else {
                1.0
            }
        }
        Role::SurfaceContainerLow => {
            if phone {
                match scheme.variant {
                    Variant::Neutral => 1.3,
                    Variant::TonalSpot => 1.25,
                    Variant::Expressive => {
                        if is_yellow {
                            1.3
                        } else {
                            1.15
                        }
                    }
                    Variant::Vibrant => 1.08,
                    _ => 1.0,
                }
            } else {
                1.0
            }
        }
        Role::SurfaceContainer => {
            if phone {
                match scheme.variant {
                    Variant::Neutral => 1.6,
                    Variant::TonalSpot => 1.4,
                    Variant::Expressive => {
                        if is_yellow {
                            1.6
                        } else {
                            1.3
                        }
                    }
                    Variant::Vibrant => 1.15,
                    _ => 1.0,
                }
            } else {
                1.0
            }
        }
        Role::SurfaceContainerHigh => {
            if phone {
                match scheme.variant {
                    Variant::Neutral => 1.9,
                    Variant::TonalSpot => 1.5,
                    Variant::Expressive => {
                        if is_yellow {
                            1.95
                        } else {
                            1.45
                        }
                    }
                    Variant::Vibrant => 1.22,
                    _ => 1.0,
                }
            } else {
                1.0
            }
        }
        // Also copied to surfaceVariant (remapped to surfaceContainerHighest).
        Role::SurfaceContainerHighest | Role::SurfaceVariant => match scheme.variant {
            Variant::Neutral => 2.2,
            Variant::TonalSpot => 1.7,
            Variant::Expressive => {
                if is_yellow {
                    2.3
                } else {
                    1.6
                }
            }
            Variant::Vibrant => 1.29,
            _ => 1.0,
        },
        // Also copied to onBackground via toBuilder().
        Role::OnSurface
        | Role::OnSurfaceVariant
        | Role::Outline
        | Role::OutlineVariant
        | Role::OnBackground => neutral_chroma_multiplier_2025(scheme),
        _ => 1.0,
    }
}

/// The raw tone function of a role (Java `DynamicColor.tone`), with the
/// per-spec dispatch. This is the *unresolved* tone; full resolution
/// (contrast adjustment, tone delta pairs) happens in [`get_tone_2021`] /
/// [`get_tone_2025`].
fn role_tone_fn(scheme: &DynamicScheme, role: Role) -> f64 {
    let s = scheme;
    let phone = s.platform == Platform::Phone;
    let watch = s.platform == Platform::Watch;
    let dark = s.is_dark;
    let neutral_hue = s.neutral_palette.hue();
    let is_yellow_neutral = Hct::is_yellow(neutral_hue);

    // Palette key colors are not overridden by ColorSpec2025.
    match role {
        Role::PrimaryPaletteKeyColor => return s.primary_palette.key_color().tone(),
        Role::SecondaryPaletteKeyColor => return s.secondary_palette.key_color().tone(),
        Role::TertiaryPaletteKeyColor => return s.tertiary_palette.key_color().tone(),
        Role::NeutralPaletteKeyColor => return s.neutral_palette.key_color().tone(),
        Role::NeutralVariantPaletteKeyColor => return s.neutral_variant_palette.key_color().tone(),
        Role::ErrorPaletteKeyColor => return s.error_palette.key_color().tone(),
        Role::Shadow | Role::Scrim => return 0.0,
        _ => {}
    }

    if use_2025(s, role) {
        match role {
            // background: remapped to surface for the 2025 spec.
            Role::Background | Role::Surface => {
                if phone {
                    if dark {
                        4.0
                    } else if is_yellow_neutral {
                        99.0
                    } else if s.variant == Variant::Vibrant {
                        97.0
                    } else {
                        98.0
                    }
                } else {
                    0.0
                }
            }
            Role::OnBackground => {
                if watch {
                    100.0
                } else {
                    get_tone(s, Role::OnSurface)
                }
            }
            Role::SurfaceDim => {
                if dark || watch {
                    4.0
                } else if is_yellow_neutral {
                    90.0
                } else if s.variant == Variant::Vibrant {
                    85.0
                } else {
                    87.0
                }
            }
            Role::SurfaceBright => {
                if dark || watch {
                    18.0
                } else if is_yellow_neutral {
                    99.0
                } else if s.variant == Variant::Vibrant {
                    97.0
                } else {
                    98.0
                }
            }
            Role::SurfaceContainerLowest => {
                if dark || watch {
                    0.0
                } else {
                    100.0
                }
            }
            Role::SurfaceContainerLow => {
                if phone {
                    if dark {
                        6.0
                    } else if is_yellow_neutral {
                        98.0
                    } else if s.variant == Variant::Vibrant {
                        95.0
                    } else {
                        96.0
                    }
                } else {
                    15.0
                }
            }
            Role::SurfaceContainer => {
                if phone {
                    if dark {
                        9.0
                    } else if is_yellow_neutral {
                        96.0
                    } else if s.variant == Variant::Vibrant {
                        92.0
                    } else {
                        94.0
                    }
                } else {
                    20.0
                }
            }
            Role::SurfaceContainerHigh => {
                if phone {
                    if dark {
                        12.0
                    } else if is_yellow_neutral {
                        94.0
                    } else if s.variant == Variant::Vibrant {
                        90.0
                    } else {
                        92.0
                    }
                } else {
                    25.0
                }
            }
            // surfaceVariant is remapped to surfaceContainerHighest.
            Role::SurfaceContainerHighest | Role::SurfaceVariant => {
                if dark || watch {
                    15.0
                } else if is_yellow_neutral {
                    92.0
                } else if s.variant == Variant::Vibrant {
                    88.0
                } else {
                    90.0
                }
            }
            Role::OnSurface => {
                if phone && s.variant == Variant::Vibrant {
                    t_max_c_cm(&s.neutral_palette, 0.0, 100.0, 1.1)
                } else {
                    // getInitialToneFromBackground(background_2025)
                    get_tone(s, background_2025(s))
                }
            }
            Role::OnSurfaceVariant | Role::Outline | Role::OutlineVariant => {
                // No explicit tone in the SPEC_2025 extension: the builder
                // substitutes getInitialToneFromBackground(background).
                get_tone(s, background_2025(s))
            }
            Role::InverseSurface => {
                if dark || watch {
                    98.0
                } else {
                    4.0
                }
            }
            Role::InverseOnSurface => get_tone(s, Role::InverseSurface),
            // surfaceTint is remapped to primary.
            Role::SurfaceTint | Role::Primary => {
                if watch {
                    if s.variant == Variant::Neutral {
                        90.0
                    } else {
                        main_tone(
                            &s.primary_palette,
                            if s.variant == Variant::TonalSpot {
                                90.0
                            } else {
                                100.0
                            },
                        )
                    }
                } else {
                    match s.variant {
                        Variant::Neutral => {
                            if dark {
                                80.0
                            } else {
                                40.0
                            }
                        }
                        Variant::TonalSpot => {
                            if dark {
                                80.0
                            } else {
                                t_max_c(&s.primary_palette, 0.0, 100.0)
                            }
                        }
                        Variant::Expressive => t_max_c(
                            &s.primary_palette,
                            0.0,
                            if dark {
                                if Hct::is_cyan(s.primary_palette.hue()) {
                                    88.0
                                } else {
                                    98.0
                                }
                            } else if Hct::is_yellow(s.primary_palette.hue()) {
                                25.0
                            } else {
                                98.0
                            },
                        ),
                        _ => t_max_c(
                            &s.primary_palette,
                            0.0,
                            if Hct::is_cyan(s.primary_palette.hue()) {
                                88.0
                            } else {
                                98.0
                            },
                        ),
                    }
                }
            }
            Role::PrimaryDim => {
                if watch {
                    if s.variant == Variant::Neutral {
                        85.0
                    } else {
                        dim_tone(
                            &s.primary_palette,
                            if s.variant == Variant::TonalSpot {
                                90.0
                            } else {
                                100.0
                            },
                        )
                    }
                } else {
                    match s.variant {
                        Variant::Neutral => 85.0,
                        Variant::TonalSpot => t_max_c(&s.primary_palette, 0.0, 90.0),
                        _ => t_max_c(&s.primary_palette, 0.0, 100.0),
                    }
                }
            }
            Role::OnPrimary => {
                let bg = if phone {
                    Role::Primary
                } else {
                    Role::PrimaryDim
                };
                get_tone(s, bg)
            }
            Role::PrimaryContainer => {
                if watch {
                    30.0
                } else {
                    match s.variant {
                        Variant::Neutral => {
                            if dark {
                                30.0
                            } else {
                                90.0
                            }
                        }
                        Variant::TonalSpot => {
                            if dark {
                                t_min_c(&s.primary_palette, 35.0, 93.0)
                            } else {
                                t_max_c(&s.primary_palette, 0.0, 90.0)
                            }
                        }
                        Variant::Expressive => {
                            if dark {
                                t_min_c(&s.primary_palette, 30.0, 93.0)
                            } else {
                                t_max_c(
                                    &s.primary_palette,
                                    78.0,
                                    if Hct::is_cyan(s.primary_palette.hue()) {
                                        88.0
                                    } else {
                                        90.0
                                    },
                                )
                            }
                        }
                        _ => {
                            if dark {
                                t_min_c(&s.primary_palette, 66.0, 93.0)
                            } else {
                                t_max_c(
                                    &s.primary_palette,
                                    66.0,
                                    if Hct::is_cyan(s.primary_palette.hue()) {
                                        88.0
                                    } else {
                                        93.0
                                    },
                                )
                            }
                        }
                    }
                }
            }
            Role::OnPrimaryContainer => get_tone(s, Role::PrimaryContainer),
            Role::InversePrimary => t_max_c(&s.primary_palette, 0.0, 100.0),
            Role::Secondary => {
                if watch {
                    if s.variant == Variant::Neutral {
                        90.0
                    } else {
                        main_tone(&s.secondary_palette, 90.0)
                    }
                } else {
                    match s.variant {
                        Variant::Neutral => {
                            if dark {
                                t_min_c(&s.secondary_palette, 0.0, 98.0)
                            } else {
                                t_max_c(&s.secondary_palette, 0.0, 100.0)
                            }
                        }
                        Variant::Vibrant => {
                            t_max_c(&s.secondary_palette, 0.0, if dark { 90.0 } else { 98.0 })
                        }
                        _ => {
                            if dark {
                                80.0
                            } else {
                                t_max_c(&s.secondary_palette, 0.0, 100.0)
                            }
                        }
                    }
                }
            }
            Role::SecondaryDim => {
                if watch {
                    if s.variant == Variant::Neutral {
                        85.0
                    } else {
                        dim_tone(&s.secondary_palette, 90.0)
                    }
                } else if s.variant == Variant::Neutral {
                    85.0
                } else {
                    t_max_c(&s.secondary_palette, 0.0, 90.0)
                }
            }
            Role::OnSecondary => {
                let bg = if phone {
                    Role::Secondary
                } else {
                    Role::SecondaryDim
                };
                get_tone(s, bg)
            }
            Role::SecondaryContainer => {
                if watch {
                    30.0
                } else {
                    match s.variant {
                        Variant::Vibrant => {
                            if dark {
                                t_min_c(&s.secondary_palette, 30.0, 40.0)
                            } else {
                                t_max_c(&s.secondary_palette, 84.0, 90.0)
                            }
                        }
                        Variant::Expressive => {
                            if dark {
                                15.0
                            } else {
                                t_max_c(&s.secondary_palette, 90.0, 95.0)
                            }
                        }
                        _ => {
                            if dark {
                                25.0
                            } else {
                                90.0
                            }
                        }
                    }
                }
            }
            Role::OnSecondaryContainer => get_tone(s, Role::SecondaryContainer),
            Role::Tertiary => {
                if watch {
                    main_tone(
                        &s.tertiary_palette,
                        if s.variant == Variant::TonalSpot {
                            90.0
                        } else {
                            100.0
                        },
                    )
                } else if matches!(s.variant, Variant::Expressive | Variant::Vibrant) {
                    t_max_c(
                        &s.tertiary_palette,
                        0.0,
                        if Hct::is_cyan(s.tertiary_palette.hue()) {
                            88.0
                        } else if dark {
                            98.0
                        } else {
                            100.0
                        },
                    )
                } else if dark {
                    t_max_c(&s.tertiary_palette, 0.0, 98.0)
                } else {
                    t_max_c(&s.tertiary_palette, 0.0, 100.0)
                }
            }
            Role::TertiaryDim => {
                if watch {
                    dim_tone(
                        &s.tertiary_palette,
                        if s.variant == Variant::TonalSpot {
                            90.0
                        } else {
                            100.0
                        },
                    )
                } else if s.variant == Variant::TonalSpot {
                    t_max_c(&s.tertiary_palette, 0.0, 90.0)
                } else {
                    t_max_c(&s.tertiary_palette, 0.0, 100.0)
                }
            }
            Role::OnTertiary => {
                let bg = if phone {
                    Role::Tertiary
                } else {
                    Role::TertiaryDim
                };
                get_tone(s, bg)
            }
            Role::TertiaryContainer => {
                if watch {
                    container_tone(
                        &s.tertiary_palette,
                        if s.variant == Variant::TonalSpot {
                            90.0
                        } else {
                            100.0
                        },
                    )
                } else {
                    match s.variant {
                        Variant::Neutral => {
                            if dark {
                                t_max_c(&s.tertiary_palette, 0.0, 93.0)
                            } else {
                                t_max_c(&s.tertiary_palette, 0.0, 96.0)
                            }
                        }
                        Variant::TonalSpot => {
                            t_max_c(&s.tertiary_palette, 0.0, if dark { 93.0 } else { 100.0 })
                        }
                        Variant::Expressive => t_max_c(
                            &s.tertiary_palette,
                            75.0,
                            if Hct::is_cyan(s.tertiary_palette.hue()) {
                                88.0
                            } else if dark {
                                93.0
                            } else {
                                100.0
                            },
                        ),
                        _ => {
                            if dark {
                                t_max_c(&s.tertiary_palette, 0.0, 93.0)
                            } else {
                                t_max_c(&s.tertiary_palette, 72.0, 100.0)
                            }
                        }
                    }
                }
            }
            Role::OnTertiaryContainer => get_tone(s, Role::TertiaryContainer),
            Role::Error => {
                if phone {
                    if dark {
                        t_min_c(&s.error_palette, 0.0, 98.0)
                    } else {
                        t_max_c(&s.error_palette, 0.0, 100.0)
                    }
                } else {
                    let starting_tone = foreground_tone(25.0, 7.0);
                    find_desired_chroma_by_tone_2025(
                        s.error_palette.hue(),
                        s.error_palette.chroma(),
                        starting_tone,
                        100.0,
                    )
                }
            }
            Role::ErrorDim => t_min_c(&s.error_palette, 0.0, 100.0),
            Role::OnError => {
                let bg = if phone { Role::Error } else { Role::ErrorDim };
                get_tone(s, bg)
            }
            Role::ErrorContainer => {
                if watch {
                    30.0
                } else if dark {
                    t_min_c(&s.error_palette, 30.0, 93.0)
                } else {
                    t_max_c(&s.error_palette, 0.0, 90.0)
                }
            }
            Role::OnErrorContainer => get_tone(s, Role::ErrorContainer),
            Role::PrimaryFixed => {
                if watch {
                    if s.variant == Variant::Neutral {
                        90.0
                    } else {
                        main_tone(
                            &s.primary_palette,
                            if s.variant == Variant::TonalSpot {
                                90.0
                            } else {
                                100.0
                            },
                        )
                    }
                } else {
                    let temp_s = s.with_mode(false, 0.0);
                    get_tone(&temp_s, Role::PrimaryContainer)
                }
            }
            Role::PrimaryFixedDim => {
                if watch {
                    if s.variant == Variant::Neutral {
                        85.0
                    } else {
                        dim_tone(
                            &s.primary_palette,
                            if s.variant == Variant::TonalSpot {
                                90.0
                            } else {
                                100.0
                            },
                        )
                    }
                } else {
                    get_tone(s, Role::PrimaryFixed)
                }
            }
            Role::OnPrimaryFixed => get_tone(s, Role::PrimaryFixedDim),
            Role::OnPrimaryFixedVariant => {
                if watch {
                    30.0
                } else {
                    get_tone(s, Role::PrimaryFixedDim)
                }
            }
            Role::SecondaryFixed => {
                if watch {
                    if s.variant == Variant::Neutral {
                        90.0
                    } else {
                        main_tone(&s.secondary_palette, 90.0)
                    }
                } else {
                    let temp_s = s.with_mode(false, 0.0);
                    get_tone(&temp_s, Role::SecondaryContainer)
                }
            }
            Role::SecondaryFixedDim => {
                if watch {
                    if s.variant == Variant::Neutral {
                        85.0
                    } else {
                        dim_tone(&s.secondary_palette, 90.0)
                    }
                } else {
                    get_tone(s, Role::SecondaryFixed)
                }
            }
            Role::OnSecondaryFixed => get_tone(s, Role::SecondaryFixedDim),
            Role::OnSecondaryFixedVariant => {
                if watch {
                    30.0
                } else {
                    get_tone(s, Role::SecondaryFixedDim)
                }
            }
            Role::TertiaryFixed => {
                if watch {
                    main_tone(
                        &s.tertiary_palette,
                        if s.variant == Variant::TonalSpot {
                            90.0
                        } else {
                            100.0
                        },
                    )
                } else {
                    let temp_s = s.with_mode(false, 0.0);
                    get_tone(&temp_s, Role::TertiaryContainer)
                }
            }
            Role::TertiaryFixedDim => {
                if watch {
                    dim_tone(
                        &s.tertiary_palette,
                        if s.variant == Variant::TonalSpot {
                            90.0
                        } else {
                            100.0
                        },
                    )
                } else {
                    get_tone(s, Role::TertiaryFixed)
                }
            }
            Role::OnTertiaryFixed => get_tone(s, Role::TertiaryFixedDim),
            Role::OnTertiaryFixedVariant => {
                if watch {
                    30.0
                } else {
                    get_tone(s, Role::TertiaryFixedDim)
                }
            }
            // Unreachable: key colors, shadow and scrim returned above.
            _ => unreachable!("role {role:?} has no SPEC_2025 tone extension"),
        }
    } else {
        // SPEC_2021 base definitions (ColorSpec2021).
        match role {
            Role::Background | Role::Surface => {
                if dark {
                    6.0
                } else {
                    98.0
                }
            }
            Role::OnBackground => {
                if dark {
                    90.0
                } else {
                    10.0
                }
            }
            Role::SurfaceDim => {
                if dark {
                    6.0
                } else {
                    ContrastCurve::new(87.0, 87.0, 80.0, 75.0).get(s.contrast_level)
                }
            }
            Role::SurfaceBright => {
                if dark {
                    ContrastCurve::new(24.0, 24.0, 29.0, 34.0).get(s.contrast_level)
                } else {
                    98.0
                }
            }
            Role::SurfaceContainerLowest => {
                if dark {
                    ContrastCurve::new(4.0, 4.0, 2.0, 0.0).get(s.contrast_level)
                } else {
                    100.0
                }
            }
            Role::SurfaceContainerLow => {
                if dark {
                    ContrastCurve::new(10.0, 10.0, 11.0, 12.0).get(s.contrast_level)
                } else {
                    ContrastCurve::new(96.0, 96.0, 96.0, 95.0).get(s.contrast_level)
                }
            }
            Role::SurfaceContainer => {
                if dark {
                    ContrastCurve::new(12.0, 12.0, 16.0, 20.0).get(s.contrast_level)
                } else {
                    ContrastCurve::new(94.0, 94.0, 92.0, 90.0).get(s.contrast_level)
                }
            }
            Role::SurfaceContainerHigh => {
                if dark {
                    ContrastCurve::new(17.0, 17.0, 21.0, 25.0).get(s.contrast_level)
                } else {
                    ContrastCurve::new(92.0, 92.0, 88.0, 85.0).get(s.contrast_level)
                }
            }
            Role::SurfaceContainerHighest => {
                if dark {
                    ContrastCurve::new(22.0, 22.0, 26.0, 30.0).get(s.contrast_level)
                } else {
                    ContrastCurve::new(90.0, 90.0, 84.0, 80.0).get(s.contrast_level)
                }
            }
            Role::OnSurface => {
                if dark {
                    90.0
                } else {
                    10.0
                }
            }
            Role::SurfaceVariant => {
                if dark {
                    30.0
                } else {
                    90.0
                }
            }
            Role::OnSurfaceVariant => {
                if dark {
                    80.0
                } else {
                    30.0
                }
            }
            Role::InverseSurface => {
                if dark {
                    90.0
                } else {
                    20.0
                }
            }
            Role::InverseOnSurface => {
                if dark {
                    20.0
                } else {
                    95.0
                }
            }
            Role::Outline => {
                if dark {
                    60.0
                } else {
                    50.0
                }
            }
            Role::OutlineVariant => {
                if dark {
                    30.0
                } else {
                    80.0
                }
            }
            Role::SurfaceTint => {
                if dark {
                    80.0
                } else {
                    40.0
                }
            }
            Role::Primary => {
                if is_monochrome(s) {
                    if dark {
                        100.0
                    } else {
                        0.0
                    }
                } else if dark {
                    80.0
                } else {
                    40.0
                }
            }
            Role::OnPrimary => {
                if is_monochrome(s) {
                    if dark {
                        10.0
                    } else {
                        90.0
                    }
                } else if dark {
                    20.0
                } else {
                    100.0
                }
            }
            Role::PrimaryContainer => {
                if is_fidelity(s) {
                    s.source_color_hct.tone()
                } else if is_monochrome(s) {
                    if dark {
                        85.0
                    } else {
                        25.0
                    }
                } else if dark {
                    30.0
                } else {
                    90.0
                }
            }
            Role::OnPrimaryContainer => {
                if is_fidelity(s) {
                    foreground_tone(role_tone_fn(s, Role::PrimaryContainer), 4.5)
                } else if is_monochrome(s) {
                    if dark {
                        0.0
                    } else {
                        100.0
                    }
                } else if dark {
                    90.0
                } else {
                    30.0
                }
            }
            Role::InversePrimary => {
                if dark {
                    40.0
                } else {
                    80.0
                }
            }
            Role::Secondary => {
                if dark {
                    80.0
                } else {
                    40.0
                }
            }
            Role::OnSecondary => {
                if is_monochrome(s) {
                    if dark {
                        10.0
                    } else {
                        100.0
                    }
                } else if dark {
                    20.0
                } else {
                    100.0
                }
            }
            Role::SecondaryContainer => {
                let initial_tone = if dark { 30.0 } else { 90.0 };
                if is_monochrome(s) {
                    if dark {
                        30.0
                    } else {
                        85.0
                    }
                } else if !is_fidelity(s) {
                    initial_tone
                } else {
                    find_desired_chroma_by_tone_2021(
                        s.secondary_palette.hue(),
                        s.secondary_palette.chroma(),
                        initial_tone,
                        !dark,
                    )
                }
            }
            Role::OnSecondaryContainer => {
                if is_monochrome(s) {
                    if dark {
                        90.0
                    } else {
                        10.0
                    }
                } else if !is_fidelity(s) {
                    if dark {
                        90.0
                    } else {
                        30.0
                    }
                } else {
                    foreground_tone(role_tone_fn(s, Role::SecondaryContainer), 4.5)
                }
            }
            Role::Tertiary => {
                if is_monochrome(s) {
                    if dark {
                        90.0
                    } else {
                        25.0
                    }
                } else if dark {
                    80.0
                } else {
                    40.0
                }
            }
            Role::OnTertiary => {
                if is_monochrome(s) {
                    if dark {
                        10.0
                    } else {
                        90.0
                    }
                } else if dark {
                    20.0
                } else {
                    100.0
                }
            }
            Role::TertiaryContainer => {
                if is_monochrome(s) {
                    if dark {
                        60.0
                    } else {
                        49.0
                    }
                } else if !is_fidelity(s) {
                    if dark {
                        30.0
                    } else {
                        90.0
                    }
                } else {
                    let proposed_hct = s.tertiary_palette.hct(s.source_color_hct.tone());
                    DislikeAnalyzer::fix_if_disliked(proposed_hct).tone()
                }
            }
            Role::OnTertiaryContainer => {
                if is_monochrome(s) {
                    if dark {
                        0.0
                    } else {
                        100.0
                    }
                } else if !is_fidelity(s) {
                    if dark {
                        90.0
                    } else {
                        30.0
                    }
                } else {
                    foreground_tone(role_tone_fn(s, Role::TertiaryContainer), 4.5)
                }
            }
            Role::Error => {
                if dark {
                    80.0
                } else {
                    40.0
                }
            }
            Role::OnError => {
                if dark {
                    20.0
                } else {
                    100.0
                }
            }
            Role::ErrorContainer => {
                if dark {
                    30.0
                } else {
                    90.0
                }
            }
            Role::OnErrorContainer => {
                if is_monochrome(s) {
                    if dark {
                        90.0
                    } else {
                        10.0
                    }
                } else if dark {
                    90.0
                } else {
                    30.0
                }
            }
            Role::PrimaryFixed => {
                if is_monochrome(s) {
                    40.0
                } else {
                    90.0
                }
            }
            Role::PrimaryFixedDim => {
                if is_monochrome(s) {
                    30.0
                } else {
                    80.0
                }
            }
            Role::OnPrimaryFixed => {
                if is_monochrome(s) {
                    100.0
                } else {
                    10.0
                }
            }
            Role::OnPrimaryFixedVariant => {
                if is_monochrome(s) {
                    90.0
                } else {
                    30.0
                }
            }
            Role::SecondaryFixed => {
                if is_monochrome(s) {
                    80.0
                } else {
                    90.0
                }
            }
            Role::SecondaryFixedDim => {
                if is_monochrome(s) {
                    70.0
                } else {
                    80.0
                }
            }
            Role::OnSecondaryFixed => 10.0,
            Role::OnSecondaryFixedVariant => {
                if is_monochrome(s) {
                    25.0
                } else {
                    30.0
                }
            }
            Role::TertiaryFixed => {
                if is_monochrome(s) {
                    40.0
                } else {
                    90.0
                }
            }
            Role::TertiaryFixedDim => {
                if is_monochrome(s) {
                    30.0
                } else {
                    80.0
                }
            }
            Role::OnTertiaryFixed => {
                if is_monochrome(s) {
                    100.0
                } else {
                    10.0
                }
            }
            Role::OnTertiaryFixedVariant => {
                if is_monochrome(s) {
                    90.0
                } else {
                    30.0
                }
            }
            // Unreachable: key colors, shadow, scrim and the *Dim roles are
            // handled above (the *Dim roles always take the SPEC_2025 branch).
            _ => unreachable!("role {role:?} has no SPEC_2021 base tone"),
        }
    }
}

////////////////////////////////////////////////////////////////
// Color value calculations (ColorSpec.getTone / getHct)       //
////////////////////////////////////////////////////////////////

/// Java `DynamicColor.tonePrefersLightForeground`: people prefer white
/// foregrounds on ~T60-70.
fn tone_prefers_light_foreground(tone: f64) -> bool {
    java_round(tone) < 60
}

/// Java `DynamicColor.toneAllowsLightForeground`: tones less than ~T50
/// always permit white at 4.5 contrast.
#[allow(dead_code)]
fn tone_allows_light_foreground(tone: f64) -> bool {
    java_round(tone) <= 49
}

/// Java `DynamicColor.foregroundTone`: given a background tone, find a
/// foreground tone that reaches a contrast ratio as close to `ratio` as
/// possible.
fn foreground_tone(bg_tone: f64, ratio: f64) -> f64 {
    let lighter_tone = Contrast::lighter_unsafe(bg_tone, ratio);
    let darker_tone = Contrast::darker_unsafe(bg_tone, ratio);
    let lighter_ratio = Contrast::ratio_of_tones(lighter_tone, bg_tone);
    let darker_ratio = Contrast::ratio_of_tones(darker_tone, bg_tone);
    let prefer_lighter = tone_prefers_light_foreground(bg_tone);

    if prefer_lighter {
        // "Negligible difference" handles an edge case where the initial
        // contrast ratio is high and both the lighter and darker ratio fail
        // to pass that ratio.
        let negligible_difference = (lighter_ratio - darker_ratio).abs() < 0.1
            && lighter_ratio < ratio
            && darker_ratio < ratio;
        if lighter_ratio >= ratio || lighter_ratio >= darker_ratio || negligible_difference {
            lighter_tone
        } else {
            darker_tone
        }
    } else if darker_ratio >= ratio || darker_ratio >= lighter_ratio {
        darker_tone
    } else {
        lighter_tone
    }
}

/// Java `ColorSpec2021.getTone` (the SPEC_2021 resolution algorithm).
fn get_tone_2021(scheme: &DynamicScheme, role: Role) -> f64 {
    let s = scheme;
    let decreasing_contrast = s.contrast_level < 0.0;
    let tone_delta_pair = role_tone_delta_pair(s, role);

    if let Some(pair) = tone_delta_pair {
        // Case 1: dual foreground, pair of colors with delta constraint.
        let role_a = pair.role_a;
        let role_b = pair.role_b;
        let delta = pair.delta;
        let polarity = pair.polarity;
        let stay_together = pair.stay_together;

        let a_is_nearer = polarity == TonePolarity::Nearer
            || (polarity == TonePolarity::Lighter && !s.is_dark)
            || (polarity == TonePolarity::Darker && !s.is_dark);
        let nearer = if a_is_nearer { role_a } else { role_b };
        let farther = if a_is_nearer { role_b } else { role_a };
        let am_nearer = role == nearer;
        let expansion_dir = if s.is_dark { 1.0 } else { -1.0 };
        let mut n_tone = role_tone_fn(s, nearer);
        let mut f_tone = role_tone_fn(s, farther);

        // 1st round: solve to min, each.
        if let (Some(bg), Some(n_curve), Some(f_curve)) = (
            role_background(s, role),
            role_contrast_curve(s, nearer),
            role_contrast_curve(s, farther),
        ) {
            let n_contrast = n_curve.get(s.contrast_level);
            let f_contrast = f_curve.get(s.contrast_level);
            let bg_tone = get_tone(s, bg);

            // If a color is good enough, it is not adjusted.
            if Contrast::ratio_of_tones(bg_tone, n_tone) < n_contrast {
                n_tone = foreground_tone(bg_tone, n_contrast);
            }
            if Contrast::ratio_of_tones(bg_tone, f_tone) < f_contrast {
                f_tone = foreground_tone(bg_tone, f_contrast);
            }

            if decreasing_contrast {
                // If decreasing contrast, adjust color to the "bare minimum"
                // that satisfies contrast.
                n_tone = foreground_tone(bg_tone, n_contrast);
                f_tone = foreground_tone(bg_tone, f_contrast);
            }
        }

        // If constraint is not satisfied, try another round.
        if (f_tone - n_tone) * expansion_dir < delta {
            // 2nd round: expand farther to match delta.
            f_tone = MathUtils::clamp_double(0.0, 100.0, n_tone + delta * expansion_dir);
            // If constraint is not satisfied, try another round.
            if (f_tone - n_tone) * expansion_dir < delta {
                // 3rd round: contract nearer to match delta.
                n_tone = MathUtils::clamp_double(0.0, 100.0, f_tone - delta * expansion_dir);
            }
        }

        // Avoids the 50-59 awkward zone.
        if (50.0..60.0).contains(&n_tone) {
            // If `nearer` is in the awkward zone, move it away, together with
            // `farther`.
            if expansion_dir > 0.0 {
                n_tone = 60.0;
                f_tone = java_max(f_tone, n_tone + delta * expansion_dir);
            } else {
                n_tone = 49.0;
                f_tone = java_min(f_tone, n_tone + delta * expansion_dir);
            }
        } else if (50.0..60.0).contains(&f_tone) {
            if stay_together {
                // Fixes both, to avoid two colors on opposite sides of the
                // "awkward zone".
                if expansion_dir > 0.0 {
                    n_tone = 60.0;
                    f_tone = java_max(f_tone, n_tone + delta * expansion_dir);
                } else {
                    n_tone = 49.0;
                    f_tone = java_min(f_tone, n_tone + delta * expansion_dir);
                }
            } else {
                // Not required to stay together; fixes just one.
                if expansion_dir > 0.0 {
                    f_tone = 60.0;
                } else {
                    f_tone = 49.0;
                }
            }
        }

        // Returns `n_tone` if this color is `nearer`, otherwise `f_tone`.
        return if am_nearer { n_tone } else { f_tone };
    }

    // Case 2: no contrast pair; just solve for itself.
    let mut answer = role_tone_fn(s, role);

    let bg = role_background(s, role);
    let curve = role_contrast_curve(s, role);
    if bg.is_none() || curve.is_none() {
        return answer; // No adjustment for colors with no background.
    }
    let bg = bg.unwrap();
    let curve = curve.unwrap();

    let bg_tone = get_tone(s, bg);
    let desired_ratio = curve.get(s.contrast_level);

    if Contrast::ratio_of_tones(bg_tone, answer) >= desired_ratio {
        // Don't "improve" what's good enough.
    } else {
        // Rough improvement.
        answer = foreground_tone(bg_tone, desired_ratio);
    }

    if decreasing_contrast {
        answer = foreground_tone(bg_tone, desired_ratio);
    }

    if role_is_background(s, role) && (50.0..60.0).contains(&answer) {
        // Must adjust.
        answer = if Contrast::ratio_of_tones(49.0, bg_tone) >= desired_ratio {
            49.0
        } else {
            60.0
        };
    }

    let second_bg = role_second_background(s, role);
    if second_bg.is_none() {
        return answer;
    }

    // Case 3: adjust for dual backgrounds.
    let bg_tone1 = get_tone(s, bg);
    let bg_tone2 = get_tone(s, second_bg.unwrap());

    let upper = java_max(bg_tone1, bg_tone2);
    let lower = java_min(bg_tone1, bg_tone2);

    if Contrast::ratio_of_tones(upper, answer) >= desired_ratio
        && Contrast::ratio_of_tones(lower, answer) >= desired_ratio
    {
        return answer;
    }

    // The darkest light tone that satisfies the desired ratio, or -1 if such
    // ratio cannot be reached.
    let light_option = Contrast::lighter(upper, desired_ratio);
    // The lightest dark tone that satisfies the desired ratio, or -1 if such
    // ratio cannot be reached.
    let dark_option = Contrast::darker(lower, desired_ratio);

    // Tones suitable for the foreground.
    let mut availables: Vec<f64> = Vec::new();
    if light_option != -1.0 {
        availables.push(light_option);
    }
    if dark_option != -1.0 {
        availables.push(dark_option);
    }

    let prefers_light =
        tone_prefers_light_foreground(bg_tone1) || tone_prefers_light_foreground(bg_tone2);
    if prefers_light {
        return if light_option == -1.0 {
            100.0
        } else {
            light_option
        };
    }
    if availables.len() == 1 {
        return availables[0];
    }
    if dark_option == -1.0 {
        0.0
    } else {
        dark_option
    }
}

/// Java `ColorSpec2025.getTone` (the SPEC_2025 resolution algorithm).
fn get_tone_2025(scheme: &DynamicScheme, role: Role) -> f64 {
    let s = scheme;
    let tone_delta_pair = role_tone_delta_pair(s, role);

    if let Some(pair) = tone_delta_pair {
        // Case 0: tone delta pair.
        let absolute_delta = if pair.polarity == TonePolarity::Darker
            || (pair.polarity == TonePolarity::RelativeLighter && s.is_dark)
            || (pair.polarity == TonePolarity::RelativeDarker && !s.is_dark)
        {
            -pair.delta
        } else {
            pair.delta
        };

        let am_role_a = role == pair.role_a;
        let self_role = if am_role_a { pair.role_a } else { pair.role_b };
        let reference_role = if am_role_a { pair.role_b } else { pair.role_a };
        let mut self_tone = role_tone_fn(s, self_role);
        let reference_tone = get_tone(s, reference_role);
        let relative_delta = absolute_delta * if am_role_a { 1.0 } else { -1.0 };

        match pair.constraint {
            DeltaConstraint::Exact => {
                self_tone = MathUtils::clamp_double(0.0, 100.0, reference_tone + relative_delta);
            }
            DeltaConstraint::Nearer => {
                if relative_delta > 0.0 {
                    self_tone = MathUtils::clamp_double(
                        0.0,
                        100.0,
                        MathUtils::clamp_double(
                            reference_tone,
                            reference_tone + relative_delta,
                            self_tone,
                        ),
                    );
                } else {
                    self_tone = MathUtils::clamp_double(
                        0.0,
                        100.0,
                        MathUtils::clamp_double(
                            reference_tone + relative_delta,
                            reference_tone,
                            self_tone,
                        ),
                    );
                }
            }
            DeltaConstraint::Farther => {
                if relative_delta > 0.0 {
                    self_tone =
                        MathUtils::clamp_double(reference_tone + relative_delta, 100.0, self_tone);
                } else {
                    self_tone =
                        MathUtils::clamp_double(0.0, reference_tone + relative_delta, self_tone);
                }
            }
        }

        if let (Some(bg), Some(curve)) = (role_background(s, role), role_contrast_curve(s, role)) {
            let bg_tone = get_tone(s, bg);
            let self_contrast = curve.get(s.contrast_level);
            self_tone = if Contrast::ratio_of_tones(bg_tone, self_tone) >= self_contrast
                && s.contrast_level >= 0.0
            {
                self_tone
            } else {
                foreground_tone(bg_tone, self_contrast)
            };
        }

        // This can avoid the awkward tones for background colors including the
        // accent fixed colors. Accent fixed dim colors should not be adjusted.
        if s.platform == Platform::Phone && role_is_background(s, role) && !is_fixed_dim_role(role)
        {
            if self_tone >= 57.0 {
                self_tone = MathUtils::clamp_double(65.0, 100.0, self_tone);
            } else {
                self_tone = MathUtils::clamp_double(0.0, 49.0, self_tone);
            }
        }

        return self_tone;
    }

    // Case 1: no tone delta pair; just solve for itself.
    let mut answer = role_tone_fn(s, role);

    let bg = role_background(s, role);
    let curve = role_contrast_curve(s, role);
    if bg.is_none() || curve.is_none() {
        return answer; // No adjustment for colors with no background.
    }
    let bg = bg.unwrap();
    let curve = curve.unwrap();

    let bg_tone = get_tone(s, bg);
    let desired_ratio = curve.get(s.contrast_level);

    // Recalculate the tone from desired contrast ratio if the current
    // contrast ratio is not enough or desired contrast level is decreasing
    // (<0).
    answer =
        if Contrast::ratio_of_tones(bg_tone, answer) >= desired_ratio && s.contrast_level >= 0.0 {
            answer
        } else {
            foreground_tone(bg_tone, desired_ratio)
        };

    // This can avoid the awkward tones for background colors including the
    // accent fixed colors. Accent fixed dim colors should not be adjusted.
    if s.platform == Platform::Phone && role_is_background(s, role) && !is_fixed_dim_role(role) {
        if answer >= 57.0 {
            answer = MathUtils::clamp_double(65.0, 100.0, answer);
        } else {
            answer = MathUtils::clamp_double(0.0, 49.0, answer);
        }
    } else if s.platform == Platform::Watch
        && role_is_background(s, role)
        && (50.0..60.0).contains(&answer)
    {
        answer = if Contrast::ratio_of_tones(49.0, bg_tone) >= desired_ratio {
            49.0
        } else {
            60.0
        };
    }

    let second_bg = role_second_background(s, role);
    if second_bg.is_none() {
        return answer;
    }

    // Case 2: adjust for dual backgrounds.
    let bg_tone1 = get_tone(s, bg);
    let bg_tone2 = get_tone(s, second_bg.unwrap());
    let upper = java_max(bg_tone1, bg_tone2);
    let lower = java_min(bg_tone1, bg_tone2);

    if Contrast::ratio_of_tones(upper, answer) >= desired_ratio
        && Contrast::ratio_of_tones(lower, answer) >= desired_ratio
    {
        return answer;
    }

    // The darkest light tone that satisfies the desired ratio, or -1 if such
    // ratio cannot be reached.
    let light_option = Contrast::lighter(upper, desired_ratio);
    // The lightest dark tone that satisfies the desired ratio, or -1 if such
    // ratio cannot be reached.
    let dark_option = Contrast::darker(lower, desired_ratio);

    // Tones suitable for the foreground.
    let mut availables: Vec<f64> = Vec::new();
    if light_option != -1.0 {
        availables.push(light_option);
    }
    if dark_option != -1.0 {
        availables.push(dark_option);
    }

    let prefers_light =
        tone_prefers_light_foreground(bg_tone1) || tone_prefers_light_foreground(bg_tone2);
    if prefers_light {
        return if light_option < 0.0 {
            100.0
        } else {
            light_option
        };
    }
    if availables.len() == 1 {
        return availables[0];
    }
    if dark_option < 0.0 {
        0.0
    } else {
        dark_option
    }
}

/// Java `ColorSpec2021.getHct`.
fn get_hct_2021(scheme: &DynamicScheme, role: Role) -> Hct {
    // This is crucial for aesthetics: we aren't simply taking the standard
    // color and changing its tone for contrast. Rather, we find the tone for
    // contrast, then use the specified chroma from the palette to construct a
    // new color.
    let tone = get_tone_2021(scheme, role);
    role_palette(scheme, role).hct(tone)
}

/// Java `ColorSpec2025.getHct` (adds the chroma multiplier handling).
fn get_hct_2025(scheme: &DynamicScheme, role: Role) -> Hct {
    let palette = role_palette(scheme, role);
    let tone = get_tone_2025(scheme, role);
    let chroma_multiplier = role_chroma_multiplier(scheme, role);
    if chroma_multiplier == 1.0 {
        return palette.hct(tone);
    }

    let chroma = palette.chroma() * chroma_multiplier;
    if tone == 99.0 && Hct::is_yellow(palette.hue()) {
        return TonalPalette::from_hue_and_chroma(palette.hue(), chroma).hct(tone);
    }
    Hct::from(palette.hue(), chroma, tone)
}

////////////////////////////////////////////////////////////////
// ColorSpec2025 private tone helpers                          //
////////////////////////////////////////////////////////////////

/// Java `ColorSpec2025.isCloseToChroma`.
fn is_close_to_chroma(hct: &Hct, chroma: f64) -> bool {
    (hct.chroma() - chroma).abs() < 0.4
}

/// Java `ColorSpec2025.findDesiredChromaByTone(hue, chroma, startingTone,
/// endingTone)`.
fn find_desired_chroma_by_tone_2025(
    hue: f64,
    chroma: f64,
    starting_tone: f64,
    ending_tone: f64,
) -> f64 {
    if ending_tone == starting_tone {
        return starting_tone;
    }

    let mut answer = starting_tone;
    let mut potential_answer = answer;

    let mut closest_to_chroma = Hct::from(hue, chroma, starting_tone);
    if closest_to_chroma.chroma() < chroma && !is_close_to_chroma(&closest_to_chroma, chroma) {
        while closest_to_chroma.chroma() < chroma {
            let increment = if ending_tone < starting_tone {
                -1.0
            } else {
                1.0
            };
            potential_answer += increment;
            if (potential_answer < ending_tone && ending_tone < starting_tone)
                || (potential_answer > ending_tone && ending_tone > starting_tone)
            {
                return answer;
            }
            let potential_solution = Hct::from(hue, chroma, potential_answer);
            if is_close_to_chroma(&potential_solution, chroma) {
                return potential_answer;
            }

            let potential_delta = (potential_solution.chroma() - chroma).abs();
            let current_delta = (closest_to_chroma.chroma() - chroma).abs();
            if potential_delta < current_delta {
                closest_to_chroma = potential_solution;
                answer = potential_answer;
            }
        }
    }

    answer
}

/// Java `ColorSpec2021.findDesiredChromaByTone(hue, chroma, tone,
/// byDecreasingTone)` — a different function than the 2025 one of the same
/// name.
fn find_desired_chroma_by_tone_2021(
    hue: f64,
    chroma: f64,
    tone: f64,
    by_decreasing_tone: bool,
) -> f64 {
    let mut answer = tone;

    let mut closest_to_chroma = Hct::from(hue, chroma, tone);
    if closest_to_chroma.chroma() < chroma {
        let mut chroma_peak = closest_to_chroma.chroma();
        while closest_to_chroma.chroma() < chroma {
            answer += if by_decreasing_tone { -1.0 } else { 1.0 };
            let potential_solution = Hct::from(hue, chroma, answer);
            if chroma_peak > potential_solution.chroma() {
                break;
            }
            if (potential_solution.chroma() - chroma).abs() < 0.4 {
                break;
            }

            let potential_delta = (potential_solution.chroma() - chroma).abs();
            let current_delta = (closest_to_chroma.chroma() - chroma).abs();
            if potential_delta < current_delta {
                closest_to_chroma = potential_solution;
            }
            chroma_peak = java_max(chroma_peak, potential_solution.chroma());
        }
    }

    answer
}

/// Java `ColorSpec2025.mainTone`.
fn main_tone(tonal_palette: &TonalPalette, max_tone: f64) -> f64 {
    let initial_tone = max_tone;
    let ending_tone = foreground_tone(25.0, 7.0);
    find_desired_chroma_by_tone_2025(
        tonal_palette.hue(),
        tonal_palette.chroma(),
        initial_tone,
        ending_tone,
    )
}

/// Java `ColorSpec2025.dimTone`.
fn dim_tone(tonal_palette: &TonalPalette, max_tone: f64) -> f64 {
    let initial_tone = java_min(main_tone(tonal_palette, max_tone) - 5.0, max_tone);
    let ending_tone = foreground_tone(25.0, 4.5);
    find_desired_chroma_by_tone_2025(
        tonal_palette.hue(),
        tonal_palette.chroma(),
        initial_tone,
        ending_tone,
    )
}

/// Java `ColorSpec2025.containerTone`.
fn container_tone(tonal_palette: &TonalPalette, max_tone: f64) -> f64 {
    let initial_tone = java_min(dim_tone(tonal_palette, max_tone) - 5.0, max_tone);
    let ending_tone = foreground_tone(0.0, 7.0);
    find_desired_chroma_by_tone_2025(
        tonal_palette.hue(),
        tonal_palette.chroma(),
        initial_tone,
        ending_tone,
    )
}

/// Java `ColorSpec2025.findBestToneForChroma`.
fn find_best_tone_for_chroma(hue: f64, chroma: f64, tone: f64, by_decreasing_tone: bool) -> f64 {
    let mut answer = tone;
    let mut tone = tone;
    let mut best_candidate = Hct::from(hue, chroma, answer);
    while best_candidate.chroma() < chroma {
        if !(0.0..=100.0).contains(&tone) {
            break;
        }
        tone += if by_decreasing_tone { -1.0 } else { 1.0 };
        let new_candidate = Hct::from(hue, chroma, tone);
        if best_candidate.chroma() < new_candidate.chroma() {
            best_candidate = new_candidate;
            answer = tone;
        }
    }
    answer
}

/// Java `ColorSpec2025.tMaxC(palette, lowerBound, upperBound, chromaMultiplier)`.
fn t_max_c_cm(palette: &TonalPalette, lower_bound: f64, upper_bound: f64, cm: f64) -> f64 {
    let answer = find_best_tone_for_chroma(palette.hue(), palette.chroma() * cm, 100.0, true);
    MathUtils::clamp_double(lower_bound, upper_bound, answer)
}

/// Java `ColorSpec2025.tMaxC(palette, lowerBound, upperBound)`.
fn t_max_c(palette: &TonalPalette, lower_bound: f64, upper_bound: f64) -> f64 {
    t_max_c_cm(palette, lower_bound, upper_bound, 1.0)
}

/// Java `ColorSpec2025.tMinC(palette, lowerBound, upperBound)`.
fn t_min_c(palette: &TonalPalette, lower_bound: f64, upper_bound: f64) -> f64 {
    let answer = find_best_tone_for_chroma(palette.hue(), palette.chroma(), 0.0, false);
    MathUtils::clamp_double(lower_bound, upper_bound, answer)
}

////////////////////////////////////////////////////////////////
// DislikeAnalyzer (dislike/DislikeAnalyzer.java)             //
////////////////////////////////////////////////////////////////

/// Check and/or fix universally disliked colors.
/// (`dislike/DislikeAnalyzer.java`.)
pub struct DislikeAnalyzer;

impl DislikeAnalyzer {
    /// Returns true if color is disliked. Disliked is defined as a dark
    /// yellow-green that is not neutral.
    pub fn is_disliked(hct: &Hct) -> bool {
        let hue = java_round(hct.hue());
        let hue_passes = (90..=111).contains(&hue);
        let chroma_passes = java_round(hct.chroma()) > 16;
        let tone_passes = java_round(hct.tone()) < 65;
        hue_passes && chroma_passes && tone_passes
    }

    /// If color is disliked, lighten it to make it likable.
    pub fn fix_if_disliked(hct: Hct) -> Hct {
        if Self::is_disliked(&hct) {
            Hct::from(hct.hue(), hct.chroma(), 70.0)
        } else {
            hct
        }
    }
}

////////////////////////////////////////////////////////////////
// TemperatureCache (temperature/TemperatureCache.java)        //
////////////////////////////////////////////////////////////////

/// Design utilities using color temperature theory: analogous colors,
/// complementary color, and a cache to efficiently, lazily, generate data
/// for calculations when needed. (`temperature/TemperatureCache.java`.)
///
/// Java keys its temperature map by `Hct` object identity (Hct does not
/// override `equals`/`hashCode`); all lookups use the cached list elements or
/// the input itself, so this port stores temperatures in vectors parallel to
/// the hue-ordered HCT list, which is value-equivalent because
/// `rawTemperature` is a pure function of the color.
pub struct TemperatureCache {
    input: Hct,
    /// HCTs for all hues 0..=360 with the input's chroma and tone, sorted by
    /// hue (index = rounded hue).
    hcts_by_hue: Vec<Hct>,
    /// Raw temperature of each entry of `hcts_by_hue`.
    temps_by_hue: Vec<f64>,
    /// Raw temperature of the input color.
    input_temp: f64,
    /// Indices into `hcts_by_hue` (0..=360) plus `INPUT_INDEX` for the input,
    /// stably sorted by temperature (coldest first).
    sorted_by_temp: Vec<usize>,
}

/// Sentinel index for the input color in [`TemperatureCache::sorted_by_temp`].
const INPUT_INDEX: usize = 361;

impl TemperatureCache {
    /// Create a cache that allows calculation of ex. complementary and
    /// analogous colors of `input`.
    pub fn new(input: &Hct) -> TemperatureCache {
        let mut hcts_by_hue = Vec::with_capacity(361);
        let mut temps_by_hue = Vec::with_capacity(361);
        for hue in 0..=360 {
            let color_at_hue = Hct::from(hue as f64, input.chroma(), input.tone());
            temps_by_hue.push(Self::raw_temperature(&color_at_hue));
            hcts_by_hue.push(color_at_hue);
        }
        let input_temp = Self::raw_temperature(input);
        // Java: getHctsByTemp() = hctsByHue + input, stably sorted by
        // temperature (Collections.sort is stable; the comparator is
        // Double.compareTo, a total order).
        let mut sorted_by_temp: Vec<usize> = (0..=INPUT_INDEX).collect();
        sorted_by_temp.sort_by(|&a, &b| {
            let ta = if a == INPUT_INDEX {
                input_temp
            } else {
                temps_by_hue[a]
            };
            let tb = if b == INPUT_INDEX {
                input_temp
            } else {
                temps_by_hue[b]
            };
            ta.partial_cmp(&tb).unwrap_or(std::cmp::Ordering::Equal)
        });
        TemperatureCache {
            input: *input,
            hcts_by_hue,
            temps_by_hue,
            input_temp,
            sorted_by_temp,
        }
    }

    /// Value representing cool-warm factor of a color. (Java
    /// `TemperatureCache.rawTemperature`; implementation of Ou, Woodcock and
    /// Wright's algorithm, which uses Lab/LCH color space.)
    pub fn raw_temperature(color: &Hct) -> f64 {
        let lab = ColorUtils::lab_from_argb(color.to_int());
        let hue = MathUtils::sanitize_degrees_double(java_to_degrees(lab[2].atan2(lab[1])));
        let chroma = lab[1].hypot(lab[2]);
        -0.5 + 0.02
            * chroma.powf(1.07)
            * java_to_radians(MathUtils::sanitize_degrees_double(hue - 50.0)).cos()
    }

    /// Temperature of a cached HCT (index into `hcts_by_hue`, or
    /// [`INPUT_INDEX`] for the input).
    fn temp_of(&self, index: usize) -> f64 {
        if index == INPUT_INDEX {
            self.input_temp
        } else {
            self.temps_by_hue[index]
        }
    }

    /// HCT of a cached entry (index into `hcts_by_hue`, or [`INPUT_INDEX`]).
    fn hct_of(&self, index: usize) -> Hct {
        if index == INPUT_INDEX {
            self.input
        } else {
            self.hcts_by_hue[index]
        }
    }

    /// Coldest color with same chroma and tone as input.
    fn coldest(&self) -> usize {
        self.sorted_by_temp[0]
    }

    /// Warmest color with same chroma and tone as input.
    fn warmest(&self) -> usize {
        self.sorted_by_temp[self.sorted_by_temp.len() - 1]
    }

    /// Temperature relative to all colors with the same chroma and tone.
    /// Value on a scale from 0 to 1. (Java `getRelativeTemperature`.)
    fn relative_temperature_of(&self, index: usize) -> f64 {
        let range = self.temp_of(self.warmest()) - self.temp_of(self.coldest());
        let difference_from_coldest = self.temp_of(index) - self.temp_of(self.coldest());
        // Handle when there's no difference in temperature between warmest
        // and coldest: for example, at T100, only one color is available.
        if range == 0.0 {
            return 0.5;
        }
        difference_from_coldest / range
    }

    /// A color that complements the input color aesthetically. (Java
    /// `getComplement`.)
    pub fn get_complement(&self) -> Hct {
        let coldest = self.coldest();
        let coldest_hue = self.hct_of(coldest).hue();
        let coldest_temp = self.temp_of(coldest);

        let warmest = self.warmest();
        let warmest_hue = self.hct_of(warmest).hue();
        let warmest_temp = self.temp_of(warmest);
        let range = warmest_temp - coldest_temp;
        let start_hue_is_coldest_to_warmest =
            is_between(self.input.hue(), coldest_hue, warmest_hue);
        let start_hue = if start_hue_is_coldest_to_warmest {
            warmest_hue
        } else {
            coldest_hue
        };
        let end_hue = if start_hue_is_coldest_to_warmest {
            coldest_hue
        } else {
            warmest_hue
        };
        let direction_of_rotation = 1.0;
        let mut smallest_error = 1000.0;
        let mut answer = self.hcts_by_hue[java_round(self.input.hue()) as usize];

        let complement_relative_temp = 1.0 - self.relative_temperature_of(INPUT_INDEX);
        // Find the color in the other section, closest to the inverse
        // percentile of the input color. This is the complement.
        let mut hue_addend = 0.0;
        while hue_addend <= 360.0 {
            let hue =
                MathUtils::sanitize_degrees_double(start_hue + direction_of_rotation * hue_addend);
            if !is_between(hue, start_hue, end_hue) {
                hue_addend += 1.0;
                continue;
            }
            let possible_index = java_round(hue) as usize;
            let relative_temp = (self.temp_of(possible_index) - coldest_temp) / range;
            let error = (complement_relative_temp - relative_temp).abs();
            if error < smallest_error {
                smallest_error = error;
                answer = self.hcts_by_hue[possible_index];
            }
            hue_addend += 1.0;
        }
        answer
    }

    /// A set of colors with differing hues, equidistant in temperature.
    /// (Java `getAnalogousColors(count, divisions)`.)
    ///
    /// * `count`: the number of colors to return, includes the input color.
    /// * `divisions`: the number of divisions on the color wheel.
    pub fn get_analogous_colors(&self, count: usize, divisions: usize) -> Vec<Hct> {
        // The starting hue is the hue of the input color.
        let start_hue = java_round(self.input.hue()) as i32;
        let start_hct = self.hcts_by_hue[start_hue as usize];
        let mut last_temp = self.relative_temperature_of(start_hue as usize);

        let mut all_colors: Vec<Hct> = Vec::new();
        all_colors.push(start_hct);

        let mut absolute_total_temp_delta = 0.0;
        for i in 0..360 {
            let hue = MathUtils::sanitize_degrees_int(start_hue + i);
            let temp = self.relative_temperature_of(hue as usize);
            let temp_delta = (temp - last_temp).abs();
            last_temp = temp;
            absolute_total_temp_delta += temp_delta;
        }

        let mut hue_addend = 1;
        let temp_step = absolute_total_temp_delta / divisions as f64;
        let mut total_temp_delta = 0.0;
        last_temp = self.relative_temperature_of(start_hue as usize);
        while all_colors.len() < divisions {
            let hue = MathUtils::sanitize_degrees_int(start_hue + hue_addend);
            let hct = self.hcts_by_hue[hue as usize];
            let temp = self.relative_temperature_of(hue as usize);
            let temp_delta = (temp - last_temp).abs();
            total_temp_delta += temp_delta;

            let mut desired_total_temp_delta_for_index = all_colors.len() as f64 * temp_step;
            let mut index_satisfied = total_temp_delta >= desired_total_temp_delta_for_index;
            let mut index_addend = 1;
            // Keep adding this hue to the answers until its temperature is
            // insufficient.
            while index_satisfied && all_colors.len() < divisions {
                all_colors.push(hct);
                desired_total_temp_delta_for_index =
                    (all_colors.len() + index_addend) as f64 * temp_step;
                index_satisfied = total_temp_delta >= desired_total_temp_delta_for_index;
                index_addend += 1;
            }
            last_temp = temp;
            hue_addend += 1;

            if hue_addend > 360 {
                while all_colors.len() < divisions {
                    all_colors.push(hct);
                }
                break;
            }
        }

        let mut answers: Vec<Hct> = Vec::new();
        answers.push(self.input);

        let ccw_count = ((count as f64 - 1.0) / 2.0).floor() as i64;
        for i in 1..(ccw_count + 1) {
            let mut index = 0 - i;
            while index < 0 {
                index += all_colors.len() as i64;
            }
            if index >= all_colors.len() as i64 {
                index %= all_colors.len() as i64;
            }
            answers.insert(0, all_colors[index as usize]);
        }

        let cw_count = count as i64 - ccw_count - 1;
        for i in 1..(cw_count + 1) {
            let mut index = i;
            while index < 0 {
                index += all_colors.len() as i64;
            }
            if index >= all_colors.len() as i64 {
                index %= all_colors.len() as i64;
            }
            answers.push(all_colors[index as usize]);
        }

        answers
    }
}

/// Determines if an angle is between two other angles, rotating clockwise.
/// (Java `TemperatureCache.isBetween`.)
fn is_between(angle: f64, a: f64, b: f64) -> bool {
    if a < b {
        a <= angle && angle <= b
    } else {
        a <= angle || angle <= b
    }
}

////////////////////////////////////////////////////////////////
// Named role getters (Java DynamicScheme.getXxx)             //
////////////////////////////////////////////////////////////////

macro_rules! impl_named_role_getters {
    ($(($rust_name:ident, $role:ident, $java_name:literal)),* $(,)?) => {
        impl DynamicScheme {
            $(
                #[doc = concat!("Returns the ARGB color of the `", $java_name, "` role, resolved against this scheme (Java `DynamicScheme.get", $java_name, "`).")]
                pub fn $rust_name(&self) -> u32 {
                    self.role_argb(Role::$role)
                }
            )*
        }
    };
}

impl_named_role_getters! {
    (primary_palette_key_color, PrimaryPaletteKeyColor, "PrimaryPaletteKeyColor"),
    (secondary_palette_key_color, SecondaryPaletteKeyColor, "SecondaryPaletteKeyColor"),
    (tertiary_palette_key_color, TertiaryPaletteKeyColor, "TertiaryPaletteKeyColor"),
    (neutral_palette_key_color, NeutralPaletteKeyColor, "NeutralPaletteKeyColor"),
    (neutral_variant_palette_key_color, NeutralVariantPaletteKeyColor, "NeutralVariantPaletteKeyColor"),
    (error_palette_key_color, ErrorPaletteKeyColor, "ErrorPaletteKeyColor"),
    (background, Background, "Background"),
    (on_background, OnBackground, "OnBackground"),
    (surface, Surface, "Surface"),
    (surface_dim, SurfaceDim, "SurfaceDim"),
    (surface_bright, SurfaceBright, "SurfaceBright"),
    (surface_container_lowest, SurfaceContainerLowest, "SurfaceContainerLowest"),
    (surface_container_low, SurfaceContainerLow, "SurfaceContainerLow"),
    (surface_container, SurfaceContainer, "SurfaceContainer"),
    (surface_container_high, SurfaceContainerHigh, "SurfaceContainerHigh"),
    (surface_container_highest, SurfaceContainerHighest, "SurfaceContainerHighest"),
    (on_surface, OnSurface, "OnSurface"),
    (surface_variant, SurfaceVariant, "SurfaceVariant"),
    (on_surface_variant, OnSurfaceVariant, "OnSurfaceVariant"),
    (inverse_surface, InverseSurface, "InverseSurface"),
    (inverse_on_surface, InverseOnSurface, "InverseOnSurface"),
    (outline, Outline, "Outline"),
    (outline_variant, OutlineVariant, "OutlineVariant"),
    (shadow, Shadow, "Shadow"),
    (scrim, Scrim, "Scrim"),
    (surface_tint, SurfaceTint, "SurfaceTint"),
    (primary, Primary, "Primary"),
    (primary_dim, PrimaryDim, "PrimaryDim"),
    (on_primary, OnPrimary, "OnPrimary"),
    (primary_container, PrimaryContainer, "PrimaryContainer"),
    (on_primary_container, OnPrimaryContainer, "OnPrimaryContainer"),
    (inverse_primary, InversePrimary, "InversePrimary"),
    (primary_fixed, PrimaryFixed, "PrimaryFixed"),
    (primary_fixed_dim, PrimaryFixedDim, "PrimaryFixedDim"),
    (on_primary_fixed, OnPrimaryFixed, "OnPrimaryFixed"),
    (on_primary_fixed_variant, OnPrimaryFixedVariant, "OnPrimaryFixedVariant"),
    (secondary, Secondary, "Secondary"),
    (secondary_dim, SecondaryDim, "SecondaryDim"),
    (on_secondary, OnSecondary, "OnSecondary"),
    (secondary_container, SecondaryContainer, "SecondaryContainer"),
    (on_secondary_container, OnSecondaryContainer, "OnSecondaryContainer"),
    (secondary_fixed, SecondaryFixed, "SecondaryFixed"),
    (secondary_fixed_dim, SecondaryFixedDim, "SecondaryFixedDim"),
    (on_secondary_fixed, OnSecondaryFixed, "OnSecondaryFixed"),
    (on_secondary_fixed_variant, OnSecondaryFixedVariant, "OnSecondaryFixedVariant"),
    (tertiary, Tertiary, "Tertiary"),
    (tertiary_dim, TertiaryDim, "TertiaryDim"),
    (on_tertiary, OnTertiary, "OnTertiary"),
    (tertiary_container, TertiaryContainer, "TertiaryContainer"),
    (on_tertiary_container, OnTertiaryContainer, "OnTertiaryContainer"),
    (tertiary_fixed, TertiaryFixed, "TertiaryFixed"),
    (tertiary_fixed_dim, TertiaryFixedDim, "TertiaryFixedDim"),
    (on_tertiary_fixed, OnTertiaryFixed, "OnTertiaryFixed"),
    (on_tertiary_fixed_variant, OnTertiaryFixedVariant, "OnTertiaryFixedVariant"),
    (error, Error, "Error"),
    (error_dim, ErrorDim, "ErrorDim"),
    (on_error, OnError, "OnError"),
    (error_container, ErrorContainer, "ErrorContainer"),
    (on_error_container, OnErrorContainer, "OnErrorContainer"),
}

////////////////////////////////////////////////////////////////
// Tests                                                      //
////////////////////////////////////////////////////////////////

#[cfg(test)]
mod tests {
    use super::*;

    /// One scheme case with its 59 expected role ARGB values (in [`Role::ALL`]
    /// order). Expected values are never computed with the code under test:
    /// `source` names the origin — either the MaterialKolor conformance
    /// fixture `UpstreamRoleGoldenData.kt` (generated from the raw upstream
    /// Kotlin at revision bd811e4) or a full-precision dump of the pinned
    /// Java reference at the same revision (which was itself verified to
    /// match the fixture bit-exactly on all 12 SPEC_2021/SPEC_2025 fixture
    /// rows).
    struct Case {
        variant: Variant,
        spec: SpecVersion,
        is_dark: bool,
        contrast: f64,
        platform: Platform,
        seeds: &'static [u32],
        source: &'static str,
        expected: [u32; 59],
    }

    fn build(case: &Case) -> DynamicScheme {
        let seeds: Vec<Hct> = case.seeds.iter().map(|&s| Hct::from_int(s)).collect();
        match case.variant {
            Variant::TonalSpot => DynamicScheme::tonal_spot(
                &seeds,
                case.is_dark,
                case.contrast,
                case.spec,
                case.platform,
            ),
            Variant::Neutral => DynamicScheme::neutral(
                &seeds,
                case.is_dark,
                case.contrast,
                case.spec,
                case.platform,
            ),
            Variant::Vibrant => DynamicScheme::vibrant(
                &seeds,
                case.is_dark,
                case.contrast,
                case.spec,
                case.platform,
            ),
            Variant::Expressive => DynamicScheme::expressive(
                &seeds,
                case.is_dark,
                case.contrast,
                case.spec,
                case.platform,
            ),
            Variant::Fidelity => DynamicScheme::fidelity(
                &seeds,
                case.is_dark,
                case.contrast,
                case.spec,
                case.platform,
            ),
            Variant::Content => DynamicScheme::content(
                &seeds,
                case.is_dark,
                case.contrast,
                case.spec,
                case.platform,
            ),
            Variant::Rainbow => DynamicScheme::rainbow(
                &seeds,
                case.is_dark,
                case.contrast,
                case.spec,
                case.platform,
            ),
            Variant::FruitSalad => DynamicScheme::fruit_salad(
                &seeds,
                case.is_dark,
                case.contrast,
                case.spec,
                case.platform,
            ),
            Variant::Monochrome => DynamicScheme::monochrome(
                &seeds,
                case.is_dark,
                case.contrast,
                case.spec,
                case.platform,
            ),
            Variant::Cmf => unreachable!("Cmf is not ported"),
        }
    }

    fn check(cases: &[Case]) {
        for case in cases {
            let scheme = build(case);
            let label = format!(
                "{:?}|{:?}|{}|{}|{:?}|{:x?}",
                case.variant, case.spec, case.is_dark, case.contrast, case.platform, case.seeds
            );
            for (i, role) in Role::ALL.iter().enumerate() {
                let actual = scheme.role_argb(*role);
                assert_eq!(
                    actual,
                    case.expected[i],
                    "{label}/{} (source: {}): expected {:08x}, actual {:08x}",
                    role.golden_name(),
                    case.source,
                    case.expected[i],
                    actual
                );
            }
        }
    }

    /// All 9 variants x {PHONE light c0, PHONE dark c0, WATCH light c1,
    /// WATCH dark c1} at *requested* SPEC_2025. Six of these rows are the
    /// SPEC_2025-labeled MaterialKolor fixture rows (Neutral, Fidelity,
    /// FruitSalad); their expected values are taken verbatim from
    /// `UpstreamRoleGoldenData.kt`. Note that the Fidelity/FruitSalad rows
    /// resolve with an effective SPEC_2021 due to the upstream fallback.
    #[test]
    fn role_goldens_requested_spec_2025() {
        check(CASES_SPEC_2025);
    }

    /// The same 36 combinations at *requested* SPEC_2021 (out of Metrolist
    /// scope, but the SPEC_2021 code paths are ported because the upstream
    /// fallback needs them). Six rows are the SPEC_2021-labeled fixture rows
    /// (TonalSpot, Expressive, Rainbow).
    #[test]
    fn role_goldens_requested_spec_2021() {
        check(CASES_SPEC_2021);
    }

    #[test]
    fn role_inventory_is_complete() {
        assert_eq!(Role::ALL.len(), 59);
        let mut names: Vec<&str> = Role::ALL.iter().map(|r| r.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 59, "role names must be unique");
        let mut golden_names: Vec<&str> = Role::ALL.iter().map(|r| r.golden_name()).collect();
        golden_names.sort_unstable();
        golden_names.dedup();
        assert_eq!(golden_names.len(), 59, "golden role names must be unique");
        assert_eq!(MaterialDynamicColors::all_dynamic_colors().len(), 59);
    }

    #[test]
    fn contrast_curve_interpolates_like_java() {
        // Values derived from the Java ContrastCurve.get implementation
        // (piecewise lerp between the four anchor values).
        let curve = ContrastCurve::new(3.0, 3.0, 4.5, 7.0);
        assert_eq!(curve.get(-1.0), 3.0);
        assert_eq!(curve.get(-2.0), 3.0);
        assert_eq!(curve.get(-0.5), 3.0);
        assert_eq!(curve.get(0.0), 3.0);
        assert_eq!(curve.get(0.25), 3.75);
        assert_eq!(curve.get(0.5), 4.5);
        assert_eq!(curve.get(0.75), 5.75);
        assert_eq!(curve.get(1.0), 7.0);
        assert_eq!(curve.get(2.0), 7.0);
    }

    #[test]
    fn spec_version_fallback_matches_java() {
        use Platform::{Phone, Watch};
        use SpecVersion::{Spec2021, Spec2025, Spec2026};
        use Variant::*;
        // CMF keeps any requested version.
        assert_eq!(
            DynamicScheme::maybe_fallback_spec_version(Spec2026, Cmf, Phone),
            Spec2026
        );
        // The four "2025-native" variants map 2026 -> 2025 and keep 2025/2021.
        for v in [Expressive, Vibrant, TonalSpot, Neutral] {
            assert_eq!(
                DynamicScheme::maybe_fallback_spec_version(Spec2026, v, Phone),
                Spec2025
            );
            assert_eq!(
                DynamicScheme::maybe_fallback_spec_version(Spec2025, v, Phone),
                Spec2025
            );
            assert_eq!(
                DynamicScheme::maybe_fallback_spec_version(Spec2021, v, Phone),
                Spec2021
            );
        }
        // Content on WATCH behaves like the four above; on PHONE it falls
        // back to 2021 like the remaining variants.
        assert_eq!(
            DynamicScheme::maybe_fallback_spec_version(Spec2026, Content, Watch),
            Spec2025
        );
        assert_eq!(
            DynamicScheme::maybe_fallback_spec_version(Spec2025, Content, Watch),
            Spec2025
        );
        assert_eq!(
            DynamicScheme::maybe_fallback_spec_version(Spec2025, Content, Phone),
            Spec2021
        );
        for v in [Fidelity, Rainbow, FruitSalad, Monochrome] {
            assert_eq!(
                DynamicScheme::maybe_fallback_spec_version(Spec2025, v, Phone),
                Spec2021
            );
            assert_eq!(
                DynamicScheme::maybe_fallback_spec_version(Spec2025, v, Watch),
                Spec2021
            );
            assert_eq!(
                DynamicScheme::maybe_fallback_spec_version(Spec2026, v, Phone),
                Spec2021
            );
        }
    }

    #[test]
    fn piecewise_and_rotated_hue_match_java_doc_examples() {
        // Examples taken from the Java DynamicScheme doc comments. Note that
        // Hct re-derives its stored hue from the solved ARGB, so the source
        // hue is not exactly the requested value; the piecewise result only
        // depends on the hue interval, and the rotated result is checked as
        // "source hue + rotation" (sanitized).
        let breakpoints = [0.0, 101.0, 210.0, 360.0];
        let hues = [26.0, 39.0, 28.0];
        let rotations = [26.0, -39.0, 28.0];

        let source = Hct::from(50.0, 30.0, 50.0);
        assert!(source.hue() < 101.0);
        assert_eq!(
            DynamicScheme::get_piecewise_value(&source, &breakpoints, &hues),
            26.0
        );
        assert_eq!(
            MathUtils::sanitize_degrees_double(
                DynamicScheme::get_rotated_hue(&source, &breakpoints, &rotations) - source.hue()
            ),
            26.0
        );

        let source = Hct::from(150.0, 30.0, 50.0);
        assert!((101.0..210.0).contains(&source.hue()));
        assert_eq!(
            DynamicScheme::get_piecewise_value(&source, &breakpoints, &hues),
            39.0
        );
        assert_eq!(
            MathUtils::sanitize_degrees_double(
                DynamicScheme::get_rotated_hue(&source, &breakpoints, &rotations) - source.hue()
            ),
            MathUtils::sanitize_degrees_double(-39.0)
        );

        let source = Hct::from(300.0, 30.0, 50.0);
        assert!(source.hue() >= 210.0);
        assert_eq!(
            DynamicScheme::get_piecewise_value(&source, &breakpoints, &hues),
            28.0
        );
        assert_eq!(
            MathUtils::sanitize_degrees_double(
                DynamicScheme::get_rotated_hue(&source, &breakpoints, &rotations) - source.hue()
            ),
            28.0
        );
    }

    /// Golden values dumped from the pinned Java reference (revision bd811e4)
    /// for the exact scenario of the upstream `DynamicSchemeTest.testGetRotatedHue`
    /// (which itself only cross-compares two implementations and contains no
    /// literal expected values). Note that `Hct` re-derives the stored hue
    /// from the solved ARGB, hence the non-round source hues.
    #[test]
    fn rotated_hue_golden_from_java() {
        let breakpoints = [0.0, 42.0, 360.0];
        let rotations = [0.0, 15.0, 0.0];

        let source = Hct::from(180.0, 50.0, 50.0);
        assert_eq!(source.hue(), 180.30793297205588);
        assert_eq!(
            DynamicScheme::get_piecewise_value(&source, &breakpoints, &rotations),
            15.0
        );
        assert_eq!(
            DynamicScheme::get_rotated_hue(&source, &breakpoints, &rotations),
            195.30793297205588
        );

        // Hue below the first breakpoint interval boundary at 42: rotation 0
        // applies and the hue passes through unchanged.
        let source = Hct::from(20.0, 50.0, 50.0);
        assert_eq!(source.hue(), 19.843060103128245);
        assert_eq!(
            DynamicScheme::get_rotated_hue(&source, &breakpoints, &rotations),
            19.843060103128245
        );
    }

    #[test]
    fn dislike_analyzer_lightens_dark_yellow_greens_only() {
        // A dark yellow-green (hue ~95-111, chroma > 16, tone < 65) is
        // disliked and gets lightened to T70; other colors pass through
        // unchanged (bit-identical ARGB).
        let disliked = Hct::from(100.0, 40.0, 40.0);
        assert!(DislikeAnalyzer::is_disliked(&disliked));
        let fixed = DislikeAnalyzer::fix_if_disliked(disliked);
        assert!(fixed.tone() > disliked.tone());
        assert!((fixed.tone() - 70.0).abs() < 1.0);

        let blue = Hct::from(250.0, 40.0, 40.0);
        assert!(!DislikeAnalyzer::is_disliked(&blue));
        assert_eq!(
            DislikeAnalyzer::fix_if_disliked(blue).to_int(),
            blue.to_int()
        );
    }

    #[test]
    fn temperature_cache_complement_and_analogous() {
        let input = Hct::from_int(0xff6750a4);
        let cache = TemperatureCache::new(&input);
        let complement = cache.get_complement();
        assert_ne!(complement.to_int(), input.to_int());
        // Same chroma and tone as the input (modulo gamut limits).
        assert!((complement.tone() - input.tone()).abs() < 1.0);
        let analogous = cache.get_analogous_colors(3, 6);
        assert_eq!(analogous.len(), 3);
        assert_eq!(analogous[1].to_int(), input.to_int());
    }

    #[test]
    #[should_panic(expected = "sourceColorHctList cannot be empty")]
    fn empty_seed_list_panics() {
        let _ = DynamicScheme::tonal_spot(&[], false, 0.0, SpecVersion::Spec2025, Platform::Phone);
    }

    #[test]
    fn with_mode_keeps_palettes_and_effective_spec() {
        let seeds = [Hct::from_int(0xff6750a4)];
        let scheme =
            DynamicScheme::fidelity(&seeds, true, 0.0, SpecVersion::Spec2025, Platform::Phone);
        // Requested SPEC_2025, effective SPEC_2021 for Fidelity.
        assert_eq!(scheme.spec_version, SpecVersion::Spec2021);
        let light = scheme.with_mode(false, 0.5);
        assert!(!light.is_dark);
        assert_eq!(light.contrast_level, 0.5);
        assert_eq!(light.spec_version, scheme.spec_version);
        assert_eq!(light.variant, scheme.variant);
        assert_eq!(light.primary_palette.hue(), scheme.primary_palette.hue());
    }

    /// 36 cases at requested SPEC_2025 (see `role_goldens_requested_spec_2025`).
    const CASES_SPEC_2025: &[Case] = &[
        Case {
            variant: Variant::TonalSpot,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff7d6fa2, 0xff7b748a, 0xff956989, 0xff79767c, 0xff7a7580, 0xffc74d61, 0xfffdf7fe,
                0xff34313a, 0xfffdf7fe, 0xffded8e4, 0xfffdf7fe, 0xffffffff, 0xfff8f1fa, 0xfff2ecf5,
                0xffece6f0, 0xffe7e0ec, 0xff34313a, 0xffe7e0ec, 0xff615d68, 0xff0f0d12, 0xffa09ba1,
                0xff7d7983, 0xffb5b0bb, 0xff000000, 0xff000000, 0xff655789, 0xff655789, 0xff594b7c,
                0xfffdf7ff, 0xffd4c3fd, 0xff493c6c, 0xffd4c3fd, 0xffd4c3fd, 0xffc6b6ee, 0xff352857,
                0xff524576, 0xff625c71, 0xff565065, 0xfffdf7ff, 0xffe8def8, 0xff554f63, 0xffe8def8,
                0xffdad0ea, 0xff423c50, 0xff5f586e, 0xff7b5270, 0xff6e4664, 0xfffff7f9, 0xfff4bfe3,
                0xff5f3956, 0xfff4bfe3, 0xffe5b2d5, 0xff4a2642, 0xff694260, 0xffa8364b, 0xff6b0221,
                0xfffff7f7, 0xfff97386, 0xff6e0523,
            ],
        },
        Case {
            variant: Variant::TonalSpot,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff7c7199, 0xff7b748a, 0xff956989, 0xff79767c, 0xff7a7580, 0xffc74d61, 0xff0f0d12,
                0xffeae3ef, 0xff0f0d12, 0xff0f0d12, 0xff2e2b34, 0xff000000, 0xff141218, 0xff1b181f,
                0xff211e26, 0xff27242d, 0xffeae3ef, 0xff27242d, 0xffaea9b4, 0xfffdf7fe, 0xff575459,
                0xff78737e, 0xff4a4650, 0xff000000, 0xff000000, 0xffcdc0ec, 0xffcdc0ec, 0xffbfb2de,
                0xff443a5f, 0xff574d72, 0xffe9deff, 0xff645980, 0xffded0fe, 0xffd0c3ef, 0xff3c3256,
                0xff594e74, 0xffcbc2db, 0xffbeb5cd, 0xff433d51, 0xff3e384c, 0xffc4bbd4, 0xffe8def8,
                0xffdad0ea, 0xff423c50, 0xff5f586e, 0xffffcfef, 0xfff4bfe3, 0xff69415f, 0xfff4bfe3,
                0xff5f3956, 0xfff4bfe3, 0xffe5b2d5, 0xff4a2642, 0xff694260, 0xfff97386, 0xffc44b5f,
                0xff490013, 0xff871c34, 0xffff97a3,
            ],
        },
        Case {
            variant: Variant::TonalSpot,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xffa8655a, 0xff926f69, 0xffa2657d, 0xff89726e, 0xff89726e, 0xffba5866, 0xff000000,
                0xffffffff, 0xff000000, 0xff180b09, 0xff402520, 0xff000000, 0xff32221f, 0xff3d2c29,
                0xff493734, 0xff391f1a, 0xffffffff, 0xff391f1a, 0xfffffeff, 0xfffff8f6, 0xff000000,
                0xffe4c8c3, 0xffb9a09c, 0xff000000, 0xff000000, 0xffffffff, 0xffffffff, 0xfffdada0,
                0xff000000, 0xffde9286, 0xff000000, 0xff000000, 0xffffc0b6, 0xfffdada0, 0xff000000,
                0xff1c0000, 0xffffffff, 0xfff0c5be, 0xff000000, 0xffc49d96, 0xff000000, 0xffffd3cc,
                0xfff0c5be, 0xff000000, 0xff2b1410, 0xffffffff, 0xfff4adc8, 0xff000000, 0xffe5a0ba,
                0xff000000, 0xffffbcd5, 0xfff4adc8, 0xff000000, 0xff1a000c, 0xffffbdc3, 0xfffffeff,
                0xff000000, 0xfff38593, 0xff000000,
            ],
        },
        Case {
            variant: Variant::TonalSpot,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xffa8655a, 0xff926f69, 0xffa2657d, 0xff89726e, 0xff89726e, 0xffba5866, 0xff000000,
                0xffffffff, 0xff000000, 0xff180b09, 0xff402520, 0xff000000, 0xff32221f, 0xff3d2c29,
                0xff493734, 0xff391f1a, 0xffffffff, 0xff391f1a, 0xfffffeff, 0xfffff8f6, 0xff000000,
                0xffe4c8c3, 0xffb9a09c, 0xff000000, 0xff000000, 0xffffffff, 0xffffffff, 0xfffdada0,
                0xff000000, 0xffde9286, 0xff000000, 0xff000000, 0xffffc0b6, 0xfffdada0, 0xff000000,
                0xff1c0000, 0xffffffff, 0xfff0c5be, 0xff000000, 0xffc49d96, 0xff000000, 0xffffd3cc,
                0xfff0c5be, 0xff000000, 0xff2b1410, 0xffffffff, 0xfff4adc8, 0xff000000, 0xffe5a0ba,
                0xff000000, 0xffffbcd5, 0xfff4adc8, 0xff000000, 0xff1a000c, 0xffffbdc3, 0xfffffeff,
                0xff000000, 0xfff38593, 0xff000000,
            ],
        },
        Case {
            variant: Variant::Neutral,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "UpstreamRoleGoldenData.kt",
            expected: [
                0xff7a757f, 0xff79767a, 0xff747591, 0xff797677, 0xff797679, 0xffbd5665, 0xfffdf8f9,
                0xff333235, 0xfffdf8f9, 0xffddd9dd, 0xfffdf8f9, 0xffffffff, 0xfff7f2f4, 0xfff1edef,
                0xffece7ea, 0xffe6e1e4, 0xff333235, 0xffe6e1e4, 0xff615e61, 0xff0f0e0f, 0xff9f9c9d,
                0xff7d7a7d, 0xffb5b1b4, 0xff000000, 0xff000000, 0xff615d66, 0xff615d66, 0xff54515a,
                0xfffcf5ff, 0xffe7e0eb, 0xff545059, 0xfff8f1fd, 0xffe7e0eb, 0xffd8d2dd, 0xff413e47,
                0xff5e5a63, 0xff615e62, 0xff555256, 0xfffdf7fc, 0xffe6e1e6, 0xff535155, 0xffe6e1e6,
                0xffd8d3d8, 0xff413e42, 0xff5d5a5f, 0xff5c5d78, 0xff50516c, 0xfffbf7ff, 0xffdbdafb,
                0xff4b4c67, 0xffdbdafb, 0xffcdccec, 0xff393a53, 0xff555671, 0xff9e3f4e, 0xff4f0116,
                0xfffff7f7, 0xffff8b9a, 0xff782232,
            ],
        },
        Case {
            variant: Variant::Neutral,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff7a757f, 0xff79767a, 0xff747591, 0xff797677, 0xff797679, 0xffbd5665, 0xff0f0e0f,
                0xffe9e4e7, 0xff0f0e0f, 0xff0f0e0f, 0xff2d2b2f, 0xff000000, 0xff141314, 0xff1a191b,
                0xff201f21, 0xff272528, 0xffe9e4e7, 0xff272528, 0xffaeaaad, 0xfffdf8f9, 0xff565455,
                0xff777478, 0xff49474a, 0xff000000, 0xff000000, 0xffcac4cf, 0xffcac4cf, 0xffbcb7c1,
                0xff423f48, 0xff49454e, 0xffd4ced9, 0xff615d67, 0xffe7e0eb, 0xffd8d2dd, 0xff413e47,
                0xff5e5a63, 0xffa09da1, 0xffa09da1, 0xff211f23, 0xff3d3b3e, 0xffc2bec3, 0xffe6e1e6,
                0xffd8d3d8, 0xff413e42, 0xff5d5a5f, 0xffebe9ff, 0xffdbdafb, 0xff54546f, 0xffdbdafb,
                0xff4b4c67, 0xffdbdafb, 0xffcdccec, 0xff393a53, 0xff555671, 0xffec7c8a, 0xffb95463,
                0xff490013, 0xff7f2737, 0xffff97a3,
            ],
        },
        Case {
            variant: Variant::Neutral,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xff8c716d, 0xff827472, 0xffa86739, 0xff827472, 0xff827472, 0xffb15e69, 0xff000000,
                0xffffffff, 0xff000000, 0xff140c0b, 0xff3e2622, 0xff000000, 0xff2d2322, 0xff392e2c,
                0xff443937, 0xff35201d, 0xffffffff, 0xff35201d, 0xfffffeff, 0xfffff8f6, 0xff000000,
                0xffdccac7, 0xffb2a2a0, 0xff000000, 0xff000000, 0xffffffff, 0xffffffff, 0xffeecdc8,
                0xff000000, 0xffbd9f9a, 0xff000000, 0xff000000, 0xfffddbd5, 0xffeecdc8, 0xff000000,
                0xff2d1b18, 0xffffffff, 0xffe2d1ce, 0xff000000, 0xffb2a2a0, 0xff000000, 0xfff1dfdc,
                0xffe2d1ce, 0xff000000, 0xff271d1c, 0xffffffff, 0xfffdaf7b, 0xff000000, 0xffeea26f,
                0xff000000, 0xffffc29b, 0xfffdaf7b, 0xff000000, 0xff130500, 0xffffbdc3, 0xfffffeff,
                0xff000000, 0xffe88b96, 0xff000000,
            ],
        },
        Case {
            variant: Variant::Neutral,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "UpstreamRoleGoldenData.kt",
            expected: [
                0xff8c716d, 0xff827472, 0xffa86739, 0xff827472, 0xff827472, 0xffb15e69, 0xff000000,
                0xffffffff, 0xff000000, 0xff140c0b, 0xff3e2622, 0xff000000, 0xff2d2322, 0xff392e2c,
                0xff443937, 0xff35201d, 0xffffffff, 0xff35201d, 0xfffffeff, 0xfffff8f6, 0xff000000,
                0xffdccac7, 0xffb2a2a0, 0xff000000, 0xff000000, 0xffffffff, 0xffffffff, 0xffeecdc8,
                0xff000000, 0xffbd9f9a, 0xff000000, 0xff000000, 0xfffddbd5, 0xffeecdc8, 0xff000000,
                0xff2d1b18, 0xffffffff, 0xffe2d1ce, 0xff000000, 0xffb2a2a0, 0xff000000, 0xfff1dfdc,
                0xffe2d1ce, 0xff000000, 0xff271d1c, 0xffffffff, 0xfffdaf7b, 0xff000000, 0xffeea26f,
                0xff000000, 0xffffc29b, 0xfffdaf7b, 0xff000000, 0xff130500, 0xffffbdc3, 0xfffffeff,
                0xff000000, 0xffe88b96, 0xff000000,
            ],
        },
        Case {
            variant: Variant::Vibrant,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff8557f6, 0xff9060c7, 0xffc05178, 0xff836e99, 0xff876ba5, 0xffdb365a, 0xfffdf3ff,
                0xff38264c, 0xfffdf3ff, 0xffe5caff, 0xfffdf3ff, 0xffffffff, 0xfff9ecff, 0xfff3e2ff,
                0xffefdbff, 0xffebd4ff, 0xff38264c, 0xffebd4ff, 0xff67537c, 0xff16052a, 0xffab94c1,
                0xff836e99, 0xffbba4d2, 0xff000000, 0xff000000, 0xff6935d9, 0xff6935d9, 0xff5d24cc,
                0xfff7f0ff, 0xffac8eff, 0xff2a006f, 0xff9e79ff, 0xffac8eff, 0xffa07cff, 0xff000000,
                0xff350087, 0xff7343a9, 0xff67369c, 0xfffaefff, 0xffe3c6ff, 0xff5e2d93, 0xffe3c6ff,
                0xffd9b5ff, 0xff4a147e, 0xff68379d, 0xff9d365d, 0xff8e2951, 0xffffeff1, 0xffff8eb2,
                0xff640432, 0xffff8eb2, 0xfff67ca4, 0xff380018, 0xff70103a, 0xffb41340, 0xffa20036,
                0xffffefef, 0xfff74b6d, 0xff510017,
            ],
        },
        Case {
            variant: Variant::Vibrant,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff8557f6, 0xff9060c7, 0xffc05178, 0xff836e99, 0xff876ba5, 0xffdb365a, 0xff16052a,
                0xfff1dfff, 0xff16052a, 0xff16052a, 0xff391e58, 0xff000000, 0xff1d0832, 0xff240e3b,
                0xff2b1344, 0xff32194e, 0xfff1dfff, 0xff32194e, 0xffb9a2d0, 0xfffff7ff, 0xff604d75,
                0xff826d97, 0xff534067, 0xff000000, 0xff000000, 0xffb99fff, 0xffb99fff, 0xff8354f4,
                0xff38008d, 0xffac8eff, 0xff2a006f, 0xff6c3adc, 0xffac8eff, 0xffa07cff, 0xff000000,
                0xff350087, 0xffbf8cf7, 0xffb987f2, 0xff380069, 0xff5d2c92, 0xffe2c5ff, 0xffe3c6ff,
                0xffd9b5ff, 0xff4a147e, 0xff68379d, 0xffff97b7, 0xfffc81aa, 0xff6a0936, 0xfffc81aa,
                0xff59002b, 0xffff8eb2, 0xfff67ca4, 0xff380018, 0xff70103a, 0xffff6e84, 0xffd73357,
                0xff490013, 0xffa70138, 0xffffb2b9,
            ],
        },
        Case {
            variant: Variant::Vibrant,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xffbb5a4b, 0xffac6168, 0xff9463b4, 0xff976c6f, 0xff976c6f, 0xffba5866, 0xff000000,
                0xffffffff, 0xff000000, 0xff1f0609, 0xff491f23, 0xff000000, 0xff3b1d20, 0xff48272a,
                0xff543235, 0xff40191e, 0xffffffff, 0xff40191e, 0xfffffeff, 0xfffff8f7, 0xff000000,
                0xfff5c1c4, 0xffc99a9d, 0xff000000, 0xff000000, 0xffffffff, 0xffffffff, 0xffff8f7d,
                0xff000000, 0xfff58776, 0xff000000, 0xff000000, 0xffffc0b6, 0xffff8f7d, 0xff000000,
                0xff000000, 0xffffffff, 0xfffea6ad, 0xff000000, 0xffe28f95, 0xff000000, 0xffffbec2,
                0xfffea6ad, 0xff000000, 0xff0e0001, 0xffffffff, 0xffdda7fe, 0xff000000, 0xffce99ef,
                0xff000000, 0xffe9c0ff, 0xffdda7fe, 0xff000000, 0xff000000, 0xffffbdc3, 0xfffffeff,
                0xff000000, 0xfff38593, 0xff000000,
            ],
        },
        Case {
            variant: Variant::Vibrant,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xffbb5a4b, 0xffac6168, 0xff9463b4, 0xff976c6f, 0xff976c6f, 0xffba5866, 0xff000000,
                0xffffffff, 0xff000000, 0xff1f0609, 0xff491f23, 0xff000000, 0xff3b1d20, 0xff48272a,
                0xff543235, 0xff40191e, 0xffffffff, 0xff40191e, 0xfffffeff, 0xfffff8f7, 0xff000000,
                0xfff5c1c4, 0xffc99a9d, 0xff000000, 0xff000000, 0xffffffff, 0xffffffff, 0xffff8f7d,
                0xff000000, 0xfff58776, 0xff000000, 0xff000000, 0xffffc0b6, 0xffff8f7d, 0xff000000,
                0xff000000, 0xffffffff, 0xfffea6ad, 0xff000000, 0xffe28f95, 0xff000000, 0xffffbec2,
                0xfffea6ad, 0xff000000, 0xff0e0001, 0xffffffff, 0xffdda7fe, 0xff000000, 0xffce99ef,
                0xff000000, 0xffe9c0ff, 0xffdda7fe, 0xff000000, 0xff000000, 0xffffbdc3, 0xfffffeff,
                0xff000000, 0xfff38593, 0xff000000,
            ],
        },
        Case {
            variant: Variant::Expressive,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff8069bf, 0xff647e5c, 0xff4f8437, 0xff7f728b, 0xff8a69ae, 0xffcb495f, 0xfffff7ff,
                0xff3d2a51, 0xfffff7ff, 0xffe9d1ff, 0xfffff7ff, 0xffffffff, 0xfffbf0ff, 0xfff7e9ff,
                0xfff3e2ff, 0xffefdbff, 0xff3d2a51, 0xffefdbff, 0xff6b5681, 0xff130a1e, 0xffa697b2,
                0xff88729e, 0xffc1a8d8, 0xff000000, 0xff000000, 0xff6850a5, 0xff6850a5, 0xff5b4498,
                0xfffdf7ff, 0xffcab6ff, 0xff442c7f, 0xffbba2fe, 0xffcab6ff, 0xffbea5ff, 0xff2f1369,
                0xff4d3689, 0xff4d6645, 0xff41593a, 0xffebffe0, 0xffd3f1c7, 0xff435b3c, 0xffd3f1c7,
                0xffc5e2ba, 0xff31492b, 0xff4d6645, 0xff376b21, 0xff2b5e15, 0xffecffdc, 0xffc2ffa2,
                0xff31641b, 0xffc2ffa2, 0xffb4f095, 0xff1e5107, 0xff3b6f24, 0xffac3149, 0xff770326,
                0xfffff7f7, 0xfff76a80, 0xff68001f,
            ],
        },
        Case {
            variant: Variant::Expressive,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff7e6ea9, 0xff6c7c66, 0xff4f8437, 0xff7e7386, 0xff856d9f, 0xffcb495f, 0xff120b1a,
                0xfff1dfff, 0xff120b1a, 0xff120b1a, 0xff342545, 0xff000000, 0xff181021, 0xff1f152a,
                0xff261a33, 0xff2d203c, 0xfff1dfff, 0xff2d203c, 0xffb7a4c7, 0xfffff7ff, 0xff5b5163,
                0xff7f6f90, 0xff504260, 0xff000000, 0xff000000, 0xffc7b4f5, 0xffc7b4f5, 0xffb9a7e7,
                0xff403168, 0xff4d3d75, 0xffd8c8ff, 0xff65568f, 0xffc9b7f8, 0xffbcaaea, 0xff2d1d54,
                0xff4b3c74, 0xffbbcbb2, 0xffadbea5, 0xff364431, 0xff1c2918, 0xff98a990, 0xffe5f6db,
                0xffd7e8cd, 0xff3d4c38, 0xff596953, 0xffedffdf, 0xffbffca0, 0xff376b21, 0xffbffca0,
                0xff2f6219, 0xffc2ffa2, 0xffb4f095, 0xff1e5107, 0xff3b6f24, 0xfffd6f85, 0xffc8475d,
                0xff490013, 0xff8a1632, 0xffff97a3,
            ],
        },
        Case {
            variant: Variant::Expressive,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xffb26053, 0xff527f82, 0xff039dc6, 0xff8c716d, 0xff8c716d, 0xffba5866, 0xff000000,
                0xffffffff, 0xff000000, 0xff1a0a08, 0xff44231e, 0xff000000, 0xff34211e, 0xff402b28,
                0xff4c3633, 0xff3b1e19, 0xffffffff, 0xff3b1e19, 0xfffffeff, 0xfffff8f6, 0xff000000,
                0xffe7c7c1, 0xffbd9f9a, 0xff000000, 0xff000000, 0xffffffff, 0xffffffff, 0xfffd9c8d,
                0xff000000, 0xffea8d7e, 0xff000000, 0xff000000, 0xffffc0b6, 0xfffd9c8d, 0xff000000,
                0xff000000, 0xffffffff, 0xffaedde0, 0xff000000, 0xff80aeb1, 0xff000000, 0xffbcebee,
                0xffaedde0, 0xff000000, 0xff002426, 0xffffffff, 0xff5bcef9, 0xff000000, 0xff4ac0eb,
                0xff000000, 0xff82daff, 0xff5bcef9, 0xff000000, 0xff000a10, 0xffffbdc3, 0xfffffeff,
                0xff000000, 0xfff38593, 0xff000000,
            ],
        },
        Case {
            variant: Variant::Expressive,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xffb26053, 0xff527f82, 0xff039dc6, 0xff8c716d, 0xff8c716d, 0xffba5866, 0xff000000,
                0xffffffff, 0xff000000, 0xff1a0a08, 0xff44231e, 0xff000000, 0xff34211e, 0xff402b28,
                0xff4c3633, 0xff3b1e19, 0xffffffff, 0xff3b1e19, 0xfffffeff, 0xfffff8f6, 0xff000000,
                0xffe7c7c1, 0xffbd9f9a, 0xff000000, 0xff000000, 0xffffffff, 0xffffffff, 0xfffd9c8d,
                0xff000000, 0xffea8d7e, 0xff000000, 0xff000000, 0xffffc0b6, 0xfffd9c8d, 0xff000000,
                0xff000000, 0xffffffff, 0xffaedde0, 0xff000000, 0xff80aeb1, 0xff000000, 0xffbcebee,
                0xffaedde0, 0xff000000, 0xff002426, 0xffffffff, 0xff5bcef9, 0xff000000, 0xff4ac0eb,
                0xff000000, 0xff82daff, 0xff5bcef9, 0xff000000, 0xff000a10, 0xffffbdc3, 0xfffffeff,
                0xff000000, 0xfff38593, 0xff000000,
            ],
        },
        Case {
            variant: Variant::Fidelity,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff8069bf, 0xff7c7296, 0xffc9a74d, 0xff7a767d, 0xff7a7582, 0xffde3730, 0xfffdf7ff,
                0xff1d1b20, 0xfffdf7ff, 0xffded8e0, 0xfffdf7ff, 0xffffffff, 0xfff8f2fa, 0xfff2ecf4,
                0xffece6ee, 0xffe6e0e9, 0xff1d1b20, 0xffe7e0ee, 0xff494551, 0xff322f35, 0xfff5eff7,
                0xff7a7582, 0xffcbc4d2, 0xff000000, 0xff000000, 0xff6750a4, 0xff4f378a, 0xff7159ae,
                0xffffffff, 0xff6750a4, 0xffe0d2ff, 0xffcfbcff, 0xffe9ddff, 0xffcfbcff, 0xff22005d,
                0xff4f378a, 0xff63597c, 0xff6d6386, 0xffffffff, 0xffe1d4fd, 0xff645a7d, 0xffe9ddff,
                0xffcdc0e9, 0xff1f1635, 0xff4b4263, 0xff765b00, 0xff80640c, 0xffffffff, 0xffc9a74d,
                0xff503d00, 0xffffdf93, 0xffe7c365, 0xff241a00, 0xff594400, 0xffba1a1a, 0xffac0c12,
                0xffffffff, 0xffffdad6, 0xff93000a,
            ],
        },
        Case {
            variant: Variant::Fidelity,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "UpstreamRoleGoldenData.kt",
            expected: [
                0xff8069bf, 0xff7c7296, 0xffc9a74d, 0xff7a767d, 0xff7a7582, 0xffde3730, 0xff141218,
                0xffe6e0e9, 0xff141218, 0xff141218, 0xff3b383e, 0xff0f0d13, 0xff1d1b20, 0xff211f24,
                0xff2b292f, 0xff36343a, 0xffe6e0e9, 0xff494551, 0xffcbc4d2, 0xffe6e0e9, 0xff322f35,
                0xff948e9c, 0xff494551, 0xff000000, 0xff000000, 0xffcfbcff, 0xffcfbcff, 0xffdccdff,
                0xff381e72, 0xff6750a4, 0xffe0d2ff, 0xff6750a4, 0xffe9ddff, 0xffcfbcff, 0xff22005d,
                0xff4f378a, 0xffcdc0e9, 0xffded1fa, 0xff342b4b, 0xff4d4465, 0xffbfb2da, 0xffe9ddff,
                0xffcdc0e9, 0xff1f1635, 0xff4b4263, 0xffe7c365, 0xffffd979, 0xff3e2e00, 0xffc9a74d,
                0xff503d00, 0xffffdf93, 0xffe7c365, 0xff241a00, 0xff594400, 0xffffb4ab, 0xffffc7c0,
                0xff690005, 0xff93000a, 0xffffdad6,
            ],
        },
        Case {
            variant: Variant::Fidelity,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "UpstreamRoleGoldenData.kt",
            expected: [
                0xfffe0000, 0xffdb3c2b, 0xff007bfc, 0xff8f706b, 0xff956d67, 0xffde3730, 0xfffff8f6,
                0xff2b1613, 0xfffff8f6, 0xffd5b0aa, 0xfffff8f6, 0xffffffff, 0xffffedea, 0xffffdad4,
                0xfff2ccc5, 0xffe4beb8, 0xff000000, 0xffffdad4, 0xff000000, 0xff422a27, 0xffffffff,
                0xff422420, 0xff63413b, 0xff000000, 0xff000000, 0xffc00100, 0xff600000, 0xffbb0100,
                0xffffffff, 0xff980100, 0xffffffff, 0xffffb4a8, 0xff980100, 0xff6d0100, 0xffffffff,
                0xffffffff, 0xff600000, 0xffb31e12, 0xffffffff, 0xff980100, 0xffffffff, 0xff980100,
                0xff6d0100, 0xffffffff, 0xffffffff, 0xff002a5f, 0xff0058b9, 0xffffffff, 0xff004796,
                0xffffffff, 0xff004796, 0xff00316c, 0xffffffff, 0xffffffff, 0xff600004, 0xff480002,
                0xffffffff, 0xff98000a, 0xffffffff,
            ],
        },
        Case {
            variant: Variant::Fidelity,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xfffe0000, 0xffdb3c2b, 0xff007bfc, 0xff8f706b, 0xff956d67, 0xffde3730, 0xff210e0b,
                0xffffdad4, 0xff210e0b, 0xff210e0b, 0xff654945, 0xff000000, 0xff2f1a17, 0xff422a27,
                0xff4e3531, 0xff5b403c, 0xffffffff, 0xff603e39, 0xffffffff, 0xffffdad4, 0xff000000,
                0xffffece9, 0xffe7b8b0, 0xff000000, 0xff000000, 0xffffb4a8, 0xffffece9, 0xffff816e,
                0xff000000, 0xffffaea1, 0xff220000, 0xff950100, 0xffffdad4, 0xffffb4a8, 0xff000000,
                0xff2d0000, 0xffffece9, 0xffff816e, 0xff000000, 0xffffaea1, 0xff220000, 0xffffdad4,
                0xffffb4a8, 0xff000000, 0xff2d0000, 0xffebf0ff, 0xff74a5ff, 0xff000000, 0xffa6c3ff,
                0xff000a21, 0xffd7e2ff, 0xffacc7ff, 0xff000000, 0xff00102c, 0xffffece9, 0xfffffeff,
                0xff000000, 0xffffaea4, 0xff220001,
            ],
        },
        Case {
            variant: Variant::Content,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff8069bf, 0xff7c7296, 0xff924274, 0xff7a767d, 0xff7a7582, 0xffde3730, 0xfffdf7ff,
                0xff1d1b20, 0xfffdf7ff, 0xffded8e0, 0xfffdf7ff, 0xffffffff, 0xfff8f2fa, 0xfff2ecf4,
                0xffece6ee, 0xffe6e0e9, 0xff1d1b20, 0xffe7e0ee, 0xff494551, 0xff322f35, 0xfff5eff7,
                0xff7a7582, 0xffcbc4d2, 0xff000000, 0xff000000, 0xff6750a4, 0xff4f378a, 0xff7159ae,
                0xffffffff, 0xff6750a4, 0xffe0d2ff, 0xffcfbcff, 0xffe9ddff, 0xffcfbcff, 0xff22005d,
                0xff4f378a, 0xff63597c, 0xff6d6386, 0xffffffff, 0xffe1d4fd, 0xff645a7d, 0xffe9ddff,
                0xffcdc0e9, 0xff1f1635, 0xff4b4263, 0xff762a5b, 0xff9d4b7e, 0xffffffff, 0xff924274,
                0xffffcae5, 0xffffd8ea, 0xffffaedb, 0xff3c002b, 0xff752a5b, 0xffba1a1a, 0xffac0c12,
                0xffffffff, 0xffffdad6, 0xff93000a,
            ],
        },
        Case {
            variant: Variant::Content,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff8069bf, 0xff7c7296, 0xff924274, 0xff7a767d, 0xff7a7582, 0xffde3730, 0xff141218,
                0xffe6e0e9, 0xff141218, 0xff141218, 0xff3b383e, 0xff0f0d13, 0xff1d1b20, 0xff211f24,
                0xff2b292f, 0xff36343a, 0xffe6e0e9, 0xff494551, 0xffcbc4d2, 0xffe6e0e9, 0xff322f35,
                0xff948e9c, 0xff494551, 0xff000000, 0xff000000, 0xffcfbcff, 0xffcfbcff, 0xffdccdff,
                0xff381e72, 0xff6750a4, 0xffe0d2ff, 0xff6750a4, 0xffe9ddff, 0xffcfbcff, 0xff22005d,
                0xff4f378a, 0xffcdc0e9, 0xffded1fa, 0xff342b4b, 0xff4d4465, 0xffbfb2da, 0xffe9ddff,
                0xffcdc0e9, 0xff1f1635, 0xff4b4263, 0xffffaedb, 0xffffc3e2, 0xff5a1243, 0xff924274,
                0xffffcae5, 0xffffd8ea, 0xffffaedb, 0xff3c002b, 0xff752a5b, 0xffffb4ab, 0xffffc7c0,
                0xff690005, 0xff93000a, 0xffffdad6,
            ],
        },
        Case {
            variant: Variant::Content,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xfffe0000, 0xffad6256, 0xff0583c5, 0xff986c65, 0xff986c65, 0xffff005a, 0xff000000,
                0xffffffff, 0xff000000, 0xff1f0704, 0xff43231e, 0xff000000, 0xff3c1d18, 0xff482722,
                0xff55322d, 0xff3c1d18, 0xffffffff, 0xff3c1d18, 0xfffffeff, 0xfffff8f6, 0xff000000,
                0xfff7c2b9, 0xffcb9a92, 0xff000000, 0xff000000, 0xffffffff, 0xffffffff, 0xffff816e,
                0xff000000, 0xffff806e, 0xff000000, 0xff000000, 0xffffc0b6, 0xffff816e, 0xff000000,
                0xff000000, 0xffffffff, 0xfffda597, 0xff000000, 0xffe48f82, 0xff000000, 0xffffc0b6,
                0xfffda597, 0xff000000, 0xff000000, 0xffffffff, 0xff5cb8fd, 0xff000000, 0xff4fadf1,
                0xff000000, 0xffa5d4ff, 0xff5cb8fd, 0xff000000, 0xff000000, 0xffffbdc3, 0xfffffeff,
                0xff000000, 0xffff7d8f, 0xff000000,
            ],
        },
        Case {
            variant: Variant::Content,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xfffe0000, 0xffad6256, 0xff0583c5, 0xff986c65, 0xff986c65, 0xffff005a, 0xff000000,
                0xffffffff, 0xff000000, 0xff1f0704, 0xff43231e, 0xff000000, 0xff3c1d18, 0xff482722,
                0xff55322d, 0xff3c1d18, 0xffffffff, 0xff3c1d18, 0xfffffeff, 0xfffff8f6, 0xff000000,
                0xfff7c2b9, 0xffcb9a92, 0xff000000, 0xff000000, 0xffffffff, 0xffffffff, 0xffff816e,
                0xff000000, 0xffff806e, 0xff000000, 0xff000000, 0xffffc0b6, 0xffff816e, 0xff000000,
                0xff000000, 0xffffffff, 0xfffda597, 0xff000000, 0xffe48f82, 0xff000000, 0xffffc0b6,
                0xfffda597, 0xff000000, 0xff000000, 0xffffffff, 0xff5cb8fd, 0xff000000, 0xff4fadf1,
                0xff000000, 0xffa5d4ff, 0xff5cb8fd, 0xff000000, 0xff000000, 0xffffbdc3, 0xfffffeff,
                0xff000000, 0xffff7d8f, 0xff000000,
            ],
        },
        Case {
            variant: Variant::Rainbow,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff8069bf, 0xff7b748a, 0xff996a79, 0xff777777, 0xff777777, 0xffde3730, 0xfff9f9f9,
                0xff1b1b1b, 0xfff9f9f9, 0xffdadada, 0xfff9f9f9, 0xffffffff, 0xfff3f3f3, 0xffeeeeee,
                0xffe8e8e8, 0xffe2e2e2, 0xff1b1b1b, 0xffe2e2e2, 0xff474747, 0xff303030, 0xfff1f1f1,
                0xff777777, 0xffc6c6c6, 0xff000000, 0xff000000, 0xff6750a4, 0xff6750a4, 0xff7159ae,
                0xffffffff, 0xffe9ddff, 0xff4f378a, 0xffcfbcff, 0xffe9ddff, 0xffcfbcff, 0xff22005d,
                0xff4f378a, 0xff625b71, 0xff6b647a, 0xffffffff, 0xffe8def8, 0xff4a4458, 0xffe8def8,
                0xffcbc2db, 0xff1e192b, 0xff4a4458, 0xff7e5260, 0xff885b69, 0xffffffff, 0xffffd9e3,
                0xff633b48, 0xffffd9e3, 0xffefb8c8, 0xff31101d, 0xff633b48, 0xffba1a1a, 0xffac0c12,
                0xffffffff, 0xffffdad6, 0xff93000a,
            ],
        },
        Case {
            variant: Variant::Rainbow,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff8069bf, 0xff7b748a, 0xff996a79, 0xff777777, 0xff777777, 0xffde3730, 0xff131313,
                0xffe2e2e2, 0xff131313, 0xff131313, 0xff393939, 0xff0e0e0e, 0xff1b1b1b, 0xff1f1f1f,
                0xff2a2a2a, 0xff353535, 0xffe2e2e2, 0xff474747, 0xffc6c6c6, 0xffe2e2e2, 0xff303030,
                0xff919191, 0xff474747, 0xff000000, 0xff000000, 0xffcfbcff, 0xffcfbcff, 0xffdccdff,
                0xff381e72, 0xff4f378a, 0xffe9ddff, 0xff6750a4, 0xffe9ddff, 0xffcfbcff, 0xff22005d,
                0xff4f378a, 0xffcbc2db, 0xffe8def8, 0xff332d41, 0xff4a4458, 0xffe8def8, 0xffe8def8,
                0xffcbc2db, 0xff1e192b, 0xff4a4458, 0xffefb8c8, 0xfffec5d6, 0xff4a2532, 0xff633b48,
                0xffffd9e3, 0xffffd9e3, 0xffefb8c8, 0xff31101d, 0xff633b48, 0xffffb4ab, 0xffffc7c0,
                0xff690005, 0xff93000a, 0xffffdad6,
            ],
        },
        Case {
            variant: Variant::Rainbow,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xffbb5a4b, 0xff926f69, 0xff8a7444, 0xff777777, 0xff777777, 0xffde3730, 0xfff9f9f9,
                0xff1b1b1b, 0xfff9f9f9, 0xffb9b9b9, 0xfff9f9f9, 0xffffffff, 0xfff1f1f1, 0xffe2e2e2,
                0xffd4d4d4, 0xffc6c6c6, 0xff000000, 0xffe2e2e2, 0xff000000, 0xff303030, 0xffffffff,
                0xff2c2c2c, 0xff494949, 0xff000000, 0xff000000, 0xff9c4235, 0xff591109, 0xff983f33,
                0xffffffff, 0xff802e23, 0xffffffff, 0xffffb4a8, 0xff802e23, 0xff62170f, 0xffffffff,
                0xffffffff, 0xff3f2521, 0xff74544e, 0xffffffff, 0xff60423d, 0xffffffff, 0xff60423d,
                0xff472c27, 0xffffffff, 0xffffffff, 0xff392a01, 0xff6d592b, 0xffffffff, 0xff59471b,
                0xffffffff, 0xff59471b, 0xff403006, 0xffffffff, 0xffffffff, 0xff600004, 0xff480002,
                0xffffffff, 0xff98000a, 0xffffffff,
            ],
        },
        Case {
            variant: Variant::Rainbow,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xffbb5a4b, 0xff926f69, 0xff8a7444, 0xff777777, 0xff777777, 0xffde3730, 0xff131313,
                0xffe2e2e2, 0xff131313, 0xff131313, 0xff505050, 0xff000000, 0xff1f1f1f, 0xff303030,
                0xff3b3b3b, 0xff474747, 0xffffffff, 0xff474747, 0xffffffff, 0xffe2e2e2, 0xff000000,
                0xfff0f0f0, 0xffc2c2c2, 0xff000000, 0xff000000, 0xffffb4a8, 0xffffece9, 0xffff8f7d,
                0xff000000, 0xffffaea1, 0xff220000, 0xff7f2c22, 0xffffdad4, 0xffffb4a8, 0xff000000,
                0xff2d0000, 0xffffece9, 0xfff0c5be, 0xff000000, 0xffe3b9b2, 0xff190604, 0xffffdad4,
                0xffe7bdb6, 0xff000000, 0xff200b08, 0xffffeed0, 0xffefd49b, 0xff000000, 0xffdac089,
                0xff110a00, 0xfffbdfa6, 0xffdec48c, 0xff000000, 0xff181000, 0xffffece9, 0xfffffeff,
                0xff000000, 0xffffaea4, 0xff220001,
            ],
        },
        Case {
            variant: Variant::FruitSalad,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "UpstreamRoleGoldenData.kt",
            expected: [
                0xff247cbb, 0xff4b7ba7, 0xff7e6ea9, 0xff7a7582, 0xff7b748a, 0xffde3730, 0xfffdf7ff,
                0xff1d1a24, 0xfffdf7ff, 0xffded7e6, 0xfffdf7ff, 0xffffffff, 0xfff8f1ff, 0xfff2ebfa,
                0xffede5f4, 0xffe7e0ef, 0xff1d1a24, 0xffe8def8, 0xff4a4458, 0xff322f3a, 0xfff5eefd,
                0xff7b748a, 0xffcbc2db, 0xff000000, 0xff000000, 0xff00639c, 0xff00639c, 0xff006dab,
                0xffffffff, 0xffcee5ff, 0xff004a77, 0xff97cbff, 0xffcee5ff, 0xff97cbff, 0xff001d33,
                0xff004a77, 0xff30628c, 0xff3b6c96, 0xffffffff, 0xffcee5ff, 0xff104a73, 0xffcee5ff,
                0xff9ccbfb, 0xff001d33, 0xff104a73, 0xff65558f, 0xff6e5f99, 0xffffffff, 0xffe9ddff,
                0xff4d3d75, 0xffe9ddff, 0xffcfbdfe, 0xff201047, 0xff4d3d75, 0xffba1a1a, 0xffac0c12,
                0xffffffff, 0xffffdad6, 0xff93000a,
            ],
        },
        Case {
            variant: Variant::FruitSalad,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff247cbb, 0xff4b7ba7, 0xff7e6ea9, 0xff7a7582, 0xff7b748a, 0xffde3730, 0xff15121c,
                0xffe7e0ef, 0xff15121c, 0xff15121c, 0xff3b3743, 0xff0f0d16, 0xff1d1a24, 0xff211e28,
                0xff2c2833, 0xff37333e, 0xffe7e0ef, 0xff4a4458, 0xffcbc2db, 0xffe7e0ef, 0xff322f3a,
                0xff958da4, 0xff4a4458, 0xff000000, 0xff000000, 0xff97cbff, 0xff97cbff, 0xffb4d8ff,
                0xff003354, 0xff004a77, 0xffcee5ff, 0xff00639c, 0xffcee5ff, 0xff97cbff, 0xff001d33,
                0xff004a77, 0xff9ccbfb, 0xffb4d8ff, 0xff003354, 0xff104a73, 0xffcee5ff, 0xffcee5ff,
                0xff9ccbfb, 0xff001d33, 0xff104a73, 0xffcfbdfe, 0xffdccdff, 0xff36275d, 0xff4d3d75,
                0xffe9ddff, 0xffe9ddff, 0xffcfbdfe, 0xff201047, 0xff4d3d75, 0xffffb4ab, 0xffffc7c0,
                0xff690005, 0xff93000a, 0xffffdad6,
            ],
        },
        Case {
            variant: Variant::FruitSalad,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xffa95c9b, 0xff9d6591, 0xffad6256, 0xff89726e, 0xff926f69, 0xffde3730, 0xfffff8f6,
                0xff271815, 0xfffff8f6, 0xffcdb3af, 0xfffff8f6, 0xffffffff, 0xffffedea, 0xfff9dcd8,
                0xffeaceca, 0xffdcc0bc, 0xff000000, 0xffffdad4, 0xff000000, 0xff3d2c29, 0xffffffff,
                0xff3f2521, 0xff60423d, 0xff000000, 0xff000000, 0xff8c4381, 0xff510d4b, 0xff89407e,
                0xffffffff, 0xff742e6a, 0xffffffff, 0xffffaced, 0xff742e6a, 0xff591552, 0xffffffff,
                0xffffffff, 0xff481a42, 0xff7e4a74, 0xffffffff, 0xff693761, 0xffffffff, 0xff693761,
                0xff502149, 0xffffffff, 0xffffffff, 0xff511a13, 0xff8c483d, 0xffffffff, 0xff76362d,
                0xffffffff, 0xff76362d, 0xff592018, 0xffffffff, 0xffffffff, 0xff600004, 0xff480002,
                0xffffffff, 0xff98000a, 0xffffffff,
            ],
        },
        Case {
            variant: Variant::FruitSalad,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "UpstreamRoleGoldenData.kt",
            expected: [
                0xffa95c9b, 0xff9d6591, 0xffad6256, 0xff89726e, 0xff926f69, 0xffde3730, 0xff1e100d,
                0xfff9dcd8, 0xff1e100d, 0xff1e100d, 0xff5f4b48, 0xff000000, 0xff2b1c19, 0xff3d2c29,
                0xff493734, 0xff55423f, 0xffffffff, 0xff5d3f3b, 0xffffffff, 0xfff9dcd8, 0xff000000,
                0xffffece9, 0xffe3b9b2, 0xff000000, 0xff000000, 0xffffaced, 0xffffeaf6, 0xfffca4e9,
                0xff000000, 0xfffda6eb, 0xff1d001b, 0xff722d69, 0xffffd7f2, 0xffffaced, 0xff000000,
                0xff270024, 0xffffeaf6, 0xfff0b0e1, 0xff000000, 0xffefafdf, 0xff1d001b, 0xffffd7f2,
                0xfff3b2e3, 0xff000000, 0xff270024, 0xffffece9, 0xfffda597, 0xff000000, 0xffffaea1,
                0xff220000, 0xffffdad4, 0xffffb4a8, 0xff000000, 0xff2c0101, 0xffffece9, 0xfffffeff,
                0xff000000, 0xffffaea4, 0xff220001,
            ],
        },
        Case {
            variant: Variant::Monochrome,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xffde3730, 0xfff9f9f9,
                0xff1b1b1b, 0xfff9f9f9, 0xffdadada, 0xfff9f9f9, 0xffffffff, 0xfff3f3f3, 0xffeeeeee,
                0xffe8e8e8, 0xffe2e2e2, 0xff1b1b1b, 0xffe2e2e2, 0xff474747, 0xff303030, 0xfff1f1f1,
                0xff777777, 0xffc6c6c6, 0xff000000, 0xff000000, 0xff5e5e5e, 0xff000000, 0xff686868,
                0xffe2e2e2, 0xff3b3b3b, 0xffffffff, 0xffc6c6c6, 0xff5e5e5e, 0xff474747, 0xffffffff,
                0xffe2e2e2, 0xff5e5e5e, 0xff686868, 0xffffffff, 0xffd4d4d4, 0xff1b1b1b, 0xffc6c6c6,
                0xffababab, 0xff1b1b1b, 0xff3b3b3b, 0xff3b3b3b, 0xff686868, 0xffe2e2e2, 0xff747474,
                0xffffffff, 0xff5e5e5e, 0xff474747, 0xffffffff, 0xffe2e2e2, 0xffba1a1a, 0xffac0c12,
                0xffffffff, 0xffffdad6, 0xff410002,
            ],
        },
        Case {
            variant: Variant::Monochrome,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xffde3730, 0xff131313,
                0xffe2e2e2, 0xff131313, 0xff131313, 0xff393939, 0xff0e0e0e, 0xff1b1b1b, 0xff1f1f1f,
                0xff2a2a2a, 0xff353535, 0xffe2e2e2, 0xff474747, 0xffc6c6c6, 0xffe2e2e2, 0xff303030,
                0xff919191, 0xff474747, 0xff000000, 0xff000000, 0xffc6c6c6, 0xffffffff, 0xffffffff,
                0xff1b1b1b, 0xffd4d4d4, 0xff000000, 0xff5e5e5e, 0xff5e5e5e, 0xff474747, 0xffffffff,
                0xffe2e2e2, 0xffc6c6c6, 0xffe2e2e2, 0xff1b1b1b, 0xff474747, 0xffe2e2e2, 0xffc6c6c6,
                0xffababab, 0xff1b1b1b, 0xff3b3b3b, 0xffe2e2e2, 0xffffffff, 0xff1b1b1b, 0xff919191,
                0xff000000, 0xff5e5e5e, 0xff474747, 0xffffffff, 0xffe2e2e2, 0xffffb4ab, 0xffffc7c0,
                0xff690005, 0xff93000a, 0xffffdad6,
            ],
        },
        Case {
            variant: Variant::Monochrome,
            spec: SpecVersion::Spec2025,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xffde3730, 0xfff9f9f9,
                0xff1b1b1b, 0xfff9f9f9, 0xffb9b9b9, 0xfff9f9f9, 0xffffffff, 0xfff1f1f1, 0xffe2e2e2,
                0xffd4d4d4, 0xffc6c6c6, 0xff000000, 0xffe2e2e2, 0xff000000, 0xff303030, 0xffffffff,
                0xff2c2c2c, 0xff494949, 0xff000000, 0xff000000, 0xff5e5e5e, 0xff000000, 0xff5b5b5b,
                0xffffffff, 0xff3b3b3b, 0xffffffff, 0xffc6c6c6, 0xff494949, 0xff333333, 0xffffffff,
                0xffffffff, 0xff2c2c2c, 0xff5b5b5b, 0xffffffff, 0xff494949, 0xffffffff, 0xff494949,
                0xff333333, 0xffffffff, 0xffffffff, 0xff2c2c2c, 0xff5b5b5b, 0xffffffff, 0xff494949,
                0xffffffff, 0xff494949, 0xff333333, 0xffffffff, 0xffffffff, 0xff600004, 0xff480002,
                0xffffffff, 0xff98000a, 0xffffffff,
            ],
        },
        Case {
            variant: Variant::Monochrome,
            spec: SpecVersion::Spec2025,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xffde3730, 0xff131313,
                0xffe2e2e2, 0xff131313, 0xff131313, 0xff505050, 0xff000000, 0xff1f1f1f, 0xff303030,
                0xff3b3b3b, 0xff474747, 0xffffffff, 0xff474747, 0xffffffff, 0xffe2e2e2, 0xff000000,
                0xfff0f0f0, 0xffc2c2c2, 0xff000000, 0xff000000, 0xffc6c6c6, 0xffffffff, 0xfff1f1f1,
                0xff000000, 0xffd4d4d4, 0xff000000, 0xff484848, 0xffdedede, 0xffc2c2c2, 0xff000000,
                0xff0b0b0b, 0xfff0f0f0, 0xffd4d4d4, 0xff000000, 0xffc2c2c2, 0xff0b0b0b, 0xffdedede,
                0xffc2c2c2, 0xff000000, 0xff0b0b0b, 0xfff0f0f0, 0xfff1f1f1, 0xff000000, 0xffc2c2c2,
                0xff000000, 0xffdedede, 0xffc2c2c2, 0xff000000, 0xff0b0b0b, 0xffffece9, 0xfffffeff,
                0xff000000, 0xffffaea4, 0xff220001,
            ],
        },
    ];

    /// 36 cases at requested SPEC_2021 (see `role_goldens_requested_spec_2021`).
    const CASES_SPEC_2021: &[Case] = &[
        Case {
            variant: Variant::TonalSpot,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff7e6ea9, 0xff7b748a, 0xff996a79, 0xff7a767d, 0xff7a757f, 0xffde3730, 0xfffdf7ff,
                0xff1d1b20, 0xfffdf7ff, 0xffded8e0, 0xfffdf7ff, 0xffffffff, 0xfff8f2fa, 0xfff2ecf4,
                0xffece6ee, 0xffe6e0e9, 0xff1d1b20, 0xffe7e0eb, 0xff49454e, 0xff322f35, 0xfff5eff7,
                0xff7a757f, 0xffcac4cf, 0xff000000, 0xff000000, 0xff65558f, 0xff65558f, 0xff6e5f99,
                0xffffffff, 0xffe9ddff, 0xff4d3d75, 0xffcfbdfe, 0xffe9ddff, 0xffcfbdfe, 0xff201047,
                0xff4d3d75, 0xff625b71, 0xff6b647a, 0xffffffff, 0xffe8def8, 0xff4a4458, 0xffe8def8,
                0xffcbc2db, 0xff1e192b, 0xff4a4458, 0xff7e5260, 0xff885b69, 0xffffffff, 0xffffd9e3,
                0xff633b48, 0xffffd9e3, 0xffefb8c8, 0xff31101d, 0xff633b48, 0xffba1a1a, 0xffac0c12,
                0xffffffff, 0xffffdad6, 0xff93000a,
            ],
        },
        Case {
            variant: Variant::TonalSpot,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "UpstreamRoleGoldenData.kt",
            expected: [
                0xff7e6ea9, 0xff7b748a, 0xff996a79, 0xff7a767d, 0xff7a757f, 0xffde3730, 0xff141218,
                0xffe6e0e9, 0xff141218, 0xff141218, 0xff3b383e, 0xff0f0d13, 0xff1d1b20, 0xff211f24,
                0xff2b292f, 0xff36343a, 0xffe6e0e9, 0xff49454e, 0xffcac4cf, 0xffe6e0e9, 0xff322f35,
                0xff948f99, 0xff49454e, 0xff000000, 0xff000000, 0xffcfbdfe, 0xffcfbdfe, 0xffdccdff,
                0xff36275d, 0xff4d3d75, 0xffe9ddff, 0xff65558f, 0xffe9ddff, 0xffcfbdfe, 0xff201047,
                0xff4d3d75, 0xffcbc2db, 0xffe8def8, 0xff332d41, 0xff4a4458, 0xffe8def8, 0xffe8def8,
                0xffcbc2db, 0xff1e192b, 0xff4a4458, 0xffefb8c8, 0xfffec5d6, 0xff4a2532, 0xff633b48,
                0xffffd9e3, 0xffffd9e3, 0xffefb8c8, 0xff31101d, 0xff633b48, 0xffffb4ab, 0xffffc7c0,
                0xff690005, 0xff93000a, 0xffffdad6,
            ],
        },
        Case {
            variant: Variant::TonalSpot,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "UpstreamRoleGoldenData.kt",
            expected: [
                0xffad6256, 0xff926f69, 0xff8a7444, 0xff827472, 0xff857370, 0xffde3730, 0xfffff8f6,
                0xff231918, 0xfffff8f6, 0xffc6b5b2, 0xfffff8f6, 0xffffffff, 0xffffedea, 0xfff1dfdc,
                0xffe2d1ce, 0xffd4c3c0, 0xff000000, 0xfff5ddda, 0xff000000, 0xff392e2c, 0xffffffff,
                0xff372927, 0xff554643, 0xff000000, 0xff000000, 0xff904b40, 0xff511a13, 0xff8c483d,
                0xffffffff, 0xff76362d, 0xffffffff, 0xffffb4a8, 0xff76362d, 0xff592018, 0xffffffff,
                0xffffffff, 0xff3f2521, 0xff74544e, 0xffffffff, 0xff60423d, 0xffffffff, 0xff60423d,
                0xff472c27, 0xffffffff, 0xffffffff, 0xff392a01, 0xff6d592b, 0xffffffff, 0xff59471b,
                0xffffffff, 0xff59471b, 0xff403006, 0xffffffff, 0xffffffff, 0xff600004, 0xff480002,
                0xffffffff, 0xff98000a, 0xffffffff,
            ],
        },
        Case {
            variant: Variant::TonalSpot,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xffad6256, 0xff926f69, 0xff8a7444, 0xff827472, 0xff857370, 0xffde3730, 0xff1a1110,
                0xfff1dfdc, 0xff1a1110, 0xff1a1110, 0xff5a4d4b, 0xff000000, 0xff271d1c, 0xff392e2c,
                0xff443937, 0xff504442, 0xffffffff, 0xff534341, 0xffffffff, 0xfff1dfdc, 0xff000000,
                0xffffece9, 0xffd4beba, 0xff000000, 0xff000000, 0xffffb4a8, 0xffffece9, 0xfffda597,
                0xff000000, 0xffffaea1, 0xff220000, 0xff74352c, 0xffffdad4, 0xffffb4a8, 0xff000000,
                0xff2c0101, 0xffffece9, 0xfff0c5be, 0xff000000, 0xffe3b9b2, 0xff190604, 0xffffdad4,
                0xffe7bdb6, 0xff000000, 0xff200b08, 0xffffeed0, 0xffecd199, 0xff000000, 0xffdac089,
                0xff110a00, 0xfffbdfa6, 0xffdec48c, 0xff000000, 0xff181000, 0xffffece9, 0xfffffeff,
                0xff000000, 0xffffaea4, 0xff220001,
            ],
        },
        Case {
            variant: Variant::Neutral,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff7a7484, 0xff7a757f, 0xff7b748a, 0xff797678, 0xff797678, 0xffde3730, 0xfffdf8fa,
                0xff1c1b1d, 0xfffdf8fa, 0xffddd9db, 0xfffdf8fa, 0xffffffff, 0xfff7f2f4, 0xfff1edee,
                0xffebe7e9, 0xffe6e1e3, 0xff1c1b1d, 0xffe6e1e3, 0xff484648, 0xff313032, 0xfff4eff1,
                0xff797678, 0xffc9c5c7, 0xff000000, 0xff000000, 0xff615c6b, 0xff615c6b, 0xff6b6575,
                0xffffffff, 0xffe7dff2, 0xff494453, 0xffcbc3d5, 0xffe7dff2, 0xffcbc3d5, 0xff1d1a26,
                0xff494453, 0xff615d66, 0xff6a6670, 0xffffffff, 0xffe7e0eb, 0xff49454e, 0xffe7e0eb,
                0xffcac4cf, 0xff1d1a22, 0xff49454e, 0xff625b71, 0xff6b647a, 0xffffffff, 0xffe8def8,
                0xff4a4458, 0xffe8def8, 0xffcbc2db, 0xff1e192b, 0xff4a4458, 0xffba1a1a, 0xffac0c12,
                0xffffffff, 0xffffdad6, 0xff93000a,
            ],
        },
        Case {
            variant: Variant::Neutral,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff7a7484, 0xff7a757f, 0xff7b748a, 0xff797678, 0xff797678, 0xffde3730, 0xff141314,
                0xffe6e1e3, 0xff141314, 0xff141314, 0xff3a393a, 0xff0f0e0f, 0xff1c1b1d, 0xff201f21,
                0xff2b292b, 0xff363436, 0xffe6e1e3, 0xff484648, 0xffc9c5c7, 0xffe6e1e3, 0xff313032,
                0xff939092, 0xff484648, 0xff000000, 0xff000000, 0xffcbc3d5, 0xffcbc3d5, 0xffd9d1e3,
                0xff322e3c, 0xff494453, 0xffe7dff2, 0xff615c6b, 0xffe7dff2, 0xffcbc3d5, 0xff1d1a26,
                0xff494453, 0xffcac4cf, 0xffd8d2dd, 0xff322f38, 0xff49454e, 0xffe7e0eb, 0xffe7e0eb,
                0xffcac4cf, 0xff1d1a22, 0xff49454e, 0xffcbc2db, 0xffeee4fe, 0xff332d41, 0xff4a4458,
                0xffe8def8, 0xffe8def8, 0xffcbc2db, 0xff1e192b, 0xff4a4458, 0xffffb4ab, 0xffffc7c0,
                0xff690005, 0xff93000a, 0xffffdad6,
            ],
        },
        Case {
            variant: Variant::Neutral,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xff8c716d, 0xff857370, 0xff926f69, 0xff7c7675, 0xff7c7675, 0xffde3730, 0xfffff8f6,
                0xff1e1b1a, 0xfffff8f6, 0xffbeb7b6, 0xfffff8f6, 0xffffffff, 0xfff7efed, 0xffe9e1df,
                0xffdbd3d1, 0xffccc5c3, 0xff000000, 0xffe9e1df, 0xff000000, 0xff332f2f, 0xffffffff,
                0xff2f2b2b, 0xff4d4847, 0xff000000, 0xff000000, 0xff715954, 0xff3b2724, 0xff6e5652,
                0xffffffff, 0xff5b4440, 0xffffffff, 0xffdfbfba, 0xff5b4440, 0xff422e2a, 0xffffffff,
                0xffffffff, 0xff372927, 0xff685855, 0xffffffff, 0xff554643, 0xffffffff, 0xff554643,
                0xff3d2f2d, 0xffffffff, 0xffffffff, 0xff3f2521, 0xff74544e, 0xffffffff, 0xff60423d,
                0xffffffff, 0xff60423d, 0xff472c27, 0xffffffff, 0xffffffff, 0xff600004, 0xff480002,
                0xffffffff, 0xff98000a, 0xffffffff,
            ],
        },
        Case {
            variant: Variant::Neutral,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xff8c716d, 0xff857370, 0xff926f69, 0xff7c7675, 0xff7c7675, 0xffde3730, 0xff161312,
                0xffe9e1df, 0xff161312, 0xff161312, 0xff544f4e, 0xff000000, 0xff221f1e, 0xff332f2f,
                0xff3f3a3a, 0xff4a4645, 0xffffffff, 0xff4a4645, 0xffffffff, 0xffe9e1df, 0xff000000,
                0xfff7eeed, 0xffc8c1c0, 0xff000000, 0xff000000, 0xffdfbfba, 0xffffece9, 0xffeecdc8,
                0xff000000, 0xffdbbbb6, 0xff160705, 0xff59423f, 0xfffddbd5, 0xffdfbfba, 0xff000000,
                0xff1d0d0a, 0xffffece9, 0xffe6cfcc, 0xff000000, 0xffd4beba, 0xff130907, 0xfff5ddda,
                0xffd8c2be, 0xff000000, 0xff190e0d, 0xffffece9, 0xfff0c5be, 0xff000000, 0xffe3b9b2,
                0xff190604, 0xffffdad4, 0xffe7bdb6, 0xff000000, 0xff200b08, 0xffffece9, 0xfffffeff,
                0xff000000, 0xffffaea4, 0xff220001,
            ],
        },
        Case {
            variant: Variant::Vibrant,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff6c0bff, 0xff856f92, 0xff946994, 0xff7a7582, 0xff7a7484, 0xffde3730, 0xfffdf7ff,
                0xff1d1a24, 0xfffdf7ff, 0xffded7e6, 0xfffdf7ff, 0xffffffff, 0xfff8f1ff, 0xfff2ebfa,
                0xffede5f4, 0xffe7e0ef, 0xff1d1a24, 0xffe7dff2, 0xff494453, 0xff322f3a, 0xfff5eefd,
                0xff7a7484, 0xffcbc3d5, 0xff000000, 0xff000000, 0xff6f19ff, 0xff6f19ff, 0xff6c0bff,
                0xffffffff, 0xffe9ddff, 0xff5400cc, 0xffcfbcff, 0xffe9ddff, 0xffcfbcff, 0xff22005d,
                0xff5400cc, 0xff6b5778, 0xff756082, 0xffffffff, 0xfff3daff, 0xff523f5f, 0xfff3daff,
                0xffd7bee4, 0xff251431, 0xff523f5f, 0xff79507a, 0xff835a84, 0xffffffff, 0xffffd6fc,
                0xff5f3961, 0xffffd6fc, 0xffe8b7e7, 0xff2f0d33, 0xff5f3961, 0xffba1a1a, 0xffac0c12,
                0xffffffff, 0xffffdad6, 0xff93000a,
            ],
        },
        Case {
            variant: Variant::Vibrant,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff6c0bff, 0xff856f92, 0xff946994, 0xff7a7582, 0xff7a7484, 0xffde3730, 0xff15121c,
                0xffe7e0ef, 0xff15121c, 0xff15121c, 0xff3b3743, 0xff0f0d16, 0xff1d1a24, 0xff211e28,
                0xff2c2833, 0xff37333e, 0xffe7e0ef, 0xff494453, 0xffcbc3d5, 0xffe7e0ef, 0xff322f3a,
                0xff948e9f, 0xff494453, 0xff000000, 0xff000000, 0xffcfbcff, 0xffcfbcff, 0xffdccdff,
                0xff3a0092, 0xff5400cc, 0xffe9ddff, 0xff6f19ff, 0xffe9ddff, 0xffcfbcff, 0xff22005d,
                0xff5400cc, 0xffd7bee4, 0xffe8cef6, 0xff3b2948, 0xff523f5f, 0xfff3daff, 0xfff3daff,
                0xffd7bee4, 0xff251431, 0xff523f5f, 0xffe8b7e7, 0xfffdcafb, 0xff462349, 0xff5f3961,
                0xffffd6fc, 0xffffd6fc, 0xffe8b7e7, 0xff2f0d33, 0xff5f3961, 0xffffb4ab, 0xffffc7c0,
                0xff690005, 0xff93000a, 0xffffdad6,
            ],
        },
        Case {
            variant: Variant::Vibrant,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xfffe0000, 0xff9c6c54, 0xff9f6c39, 0xff89726e, 0xff8c716d, 0xffde3730, 0xfffff8f6,
                0xff271815, 0xfffff8f6, 0xffcdb3af, 0xfffff8f6, 0xffffffff, 0xffffedea, 0xfff9dcd8,
                0xffeaceca, 0xffdcc0bc, 0xff000000, 0xfffddbd5, 0xff000000, 0xff3d2c29, 0xffffffff,
                0xff3b2724, 0xff5b4440, 0xff000000, 0xff000000, 0xffc00100, 0xff600000, 0xffbb0100,
                0xffffffff, 0xff980100, 0xffffffff, 0xffffb4a8, 0xff980100, 0xff6d0100, 0xffffffff,
                0xffffffff, 0xff462310, 0xff7d513b, 0xffffffff, 0xff683f2a, 0xffffffff, 0xff683f2a,
                0xff4d2916, 0xffffffff, 0xffffffff, 0xff452400, 0xff805121, 0xffffffff, 0xff6a3f10,
                0xffffffff, 0xff6a3f10, 0xff4e2a00, 0xffffffff, 0xffffffff, 0xff600004, 0xff480002,
                0xffffffff, 0xff98000a, 0xffffffff,
            ],
        },
        Case {
            variant: Variant::Vibrant,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xfffe0000, 0xff9c6c54, 0xff9f6c39, 0xff89726e, 0xff8c716d, 0xffde3730, 0xff1e100d,
                0xfff9dcd8, 0xff1e100d, 0xff1e100d, 0xff5f4b48, 0xff000000, 0xff2b1c19, 0xff3d2c29,
                0xff493734, 0xff55423f, 0xffffffff, 0xff58413e, 0xffffffff, 0xfff9dcd8, 0xff000000,
                0xffffece9, 0xffdbbbb6, 0xff000000, 0xff000000, 0xffffb4a8, 0xffffece9, 0xffff816e,
                0xff000000, 0xffffaea1, 0xff220000, 0xff950100, 0xffffdad4, 0xffffb4a8, 0xff000000,
                0xff2d0000, 0xffffece5, 0xffeeb499, 0xff000000, 0xfff0b69a, 0xff1a0500, 0xffffdbcb,
                0xfff4ba9e, 0xff000000, 0xff230900, 0xffffeddf, 0xfff3b47b, 0xff000000, 0xfff4b67c,
                0xff160800, 0xffffdcbf, 0xfff9ba80, 0xff000000, 0xff1e0d00, 0xffffece9, 0xfffffeff,
                0xff000000, 0xffffaea4, 0xff220001,
            ],
        },
        Case {
            variant: Variant::Expressive,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "UpstreamRoleGoldenData.kt",
            expected: [
                0xff1b8672, 0xff936b83, 0xff8d6b9b, 0xff7c757e, 0xff7e7382, 0xffde3730, 0xfffff7fd,
                0xff1f1a21, 0xfffff7fd, 0xffe1d7e2, 0xfffff7fd, 0xffffffff, 0xfffbf0fb, 0xfff5ebf6,
                0xffefe5f0, 0xffeadfea, 0xff1f1a21, 0xffecdef0, 0xff4d4351, 0xff342e37, 0xfff8edf9,
                0xff7e7383, 0xffcfc2d3, 0xff000000, 0xff000000, 0xff006b5a, 0xff006b5a, 0xff007663,
                0xffffffff, 0xff95f4dc, 0xff005143, 0xff79d7c0, 0xff95f4dc, 0xff79d7c0, 0xff00201a,
                0xff005143, 0xff79536a, 0xff835c74, 0xffffffff, 0xffffd8ed, 0xff5f3c52, 0xffffd8ed,
                0xffe8b9d4, 0xff2e1125, 0xff5f3c52, 0xff735280, 0xff7d5c8a, 0xffffffff, 0xfff7d8ff,
                0xff593b67, 0xfff7d8ff, 0xffe0b9ee, 0xff2b0e39, 0xff593b67, 0xffba1a1a, 0xffac0c12,
                0xffffffff, 0xffffdad6, 0xff93000a,
            ],
        },
        Case {
            variant: Variant::Expressive,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff1b8672, 0xff936b83, 0xff8d6b9b, 0xff7c757e, 0xff7e7382, 0xffde3730, 0xff161219,
                0xffeadfea, 0xff161219, 0xff161219, 0xff3d373f, 0xff110d14, 0xff1f1a21, 0xff231e25,
                0xff2d2830, 0xff38333b, 0xffeadfea, 0xff4d4351, 0xffcfc2d3, 0xffeadfea, 0xff342e37,
                0xff988d9d, 0xff4d4351, 0xff000000, 0xff000000, 0xff79d7c0, 0xff79d7c0, 0xff95f4dc,
                0xff00382e, 0xff005143, 0xff95f4dc, 0xff006b5a, 0xff95f4dc, 0xff79d7c0, 0xff00201a,
                0xff005143, 0xffe8b9d4, 0xfffdcce8, 0xff46263b, 0xff5f3c52, 0xffffd8ed, 0xffffd8ed,
                0xffe8b9d4, 0xff2e1125, 0xff5f3c52, 0xffe0b9ee, 0xfff1c9ff, 0xff41244f, 0xff593b67,
                0xfff7d8ff, 0xfff7d8ff, 0xffe0b9ee, 0xff2b0e39, 0xff593b67, 0xffffb4ab, 0xffffc7c0,
                0xff690005, 0xff93000a, 0xffffdad6,
            ],
        },
        Case {
            variant: Variant::Expressive,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xff5a76b3, 0xff727b4f, 0xff578156, 0xff85736c, 0xff8b7167, 0xffde3730, 0xfffff8f6,
                0xff251914, 0xfffff8f6, 0xffc9b4ac, 0xfffff8f6, 0xffffffff, 0xffffede7, 0xfff5ded5,
                0xffe6d0c8, 0xffd8c2ba, 0xff000000, 0xfffcdccf, 0xff000000, 0xff3b2d28, 0xffffffff,
                0xff3b281f, 0xff5a443b, 0xff000000, 0xff000000, 0xff415d99, 0xff012963, 0xff3d5a96,
                0xffffffff, 0xff2a4882, 0xffffffff, 0xffafc6ff, 0xff2a4882, 0xff0c306a, 0xffffffff,
                0xffffffff, 0xff272f0b, 0xff566036, 0xffffffff, 0xff444d25, 0xffffffff, 0xff444d25,
                0xff2e3611, 0xffffffff, 0xffffffff, 0xff0a3411, 0xff3c653d, 0xffffffff, 0xff2a522c,
                0xffffffff, 0xff2a522c, 0xff123a17, 0xffffffff, 0xffffffff, 0xff600004, 0xff480002,
                0xffffffff, 0xff98000a, 0xffffffff,
            ],
        },
        Case {
            variant: Variant::Expressive,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "UpstreamRoleGoldenData.kt",
            expected: [
                0xff5a76b3, 0xff727b4f, 0xff578156, 0xff85736c, 0xff8b7167, 0xffde3730, 0xff1c110c,
                0xfff5ded5, 0xff1c110c, 0xff1c110c, 0xff5c4d46, 0xff000000, 0xff291d18, 0xff3b2d28,
                0xff473833, 0xff53443d, 0xffffffff, 0xff584239, 0xffffffff, 0xfff5ded5, 0xff000000,
                0xffffece5, 0xffdbbcb0, 0xff000000, 0xff000000, 0xffafc6ff, 0xffecefff, 0xff9fbbfd,
                0xff000000, 0xffa9c2ff, 0xff000a23, 0xff284680, 0xffd9e2ff, 0xffafc6ff, 0xff000000,
                0xff00102f, 0xffebf5c0, 0xffcfdaa6, 0xff000000, 0xffbdc895, 0xff090d00, 0xffdde8b3,
                0xffc1cc99, 0xff000000, 0xff0e1300, 0xffcdfcc8, 0xffc0efbb, 0xff000000, 0xffa1ce9d,
                0xff000f02, 0xffc0efbb, 0xffa5d2a1, 0xff000000, 0xff001603, 0xffffece9, 0xfffffeff,
                0xff000000, 0xffffaea4, 0xff220001,
            ],
        },
        Case {
            variant: Variant::Fidelity,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff8069bf, 0xff7c7296, 0xffc9a74d, 0xff7a767d, 0xff7a7582, 0xffde3730, 0xfffdf7ff,
                0xff1d1b20, 0xfffdf7ff, 0xffded8e0, 0xfffdf7ff, 0xffffffff, 0xfff8f2fa, 0xfff2ecf4,
                0xffece6ee, 0xffe6e0e9, 0xff1d1b20, 0xffe7e0ee, 0xff494551, 0xff322f35, 0xfff5eff7,
                0xff7a7582, 0xffcbc4d2, 0xff000000, 0xff000000, 0xff6750a4, 0xff4f378a, 0xff7159ae,
                0xffffffff, 0xff6750a4, 0xffe0d2ff, 0xffcfbcff, 0xffe9ddff, 0xffcfbcff, 0xff22005d,
                0xff4f378a, 0xff63597c, 0xff6d6386, 0xffffffff, 0xffe1d4fd, 0xff645a7d, 0xffe9ddff,
                0xffcdc0e9, 0xff1f1635, 0xff4b4263, 0xff765b00, 0xff80640c, 0xffffffff, 0xffc9a74d,
                0xff503d00, 0xffffdf93, 0xffe7c365, 0xff241a00, 0xff594400, 0xffba1a1a, 0xffac0c12,
                0xffffffff, 0xffffdad6, 0xff93000a,
            ],
        },
        Case {
            variant: Variant::Fidelity,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff8069bf, 0xff7c7296, 0xffc9a74d, 0xff7a767d, 0xff7a7582, 0xffde3730, 0xff141218,
                0xffe6e0e9, 0xff141218, 0xff141218, 0xff3b383e, 0xff0f0d13, 0xff1d1b20, 0xff211f24,
                0xff2b292f, 0xff36343a, 0xffe6e0e9, 0xff494551, 0xffcbc4d2, 0xffe6e0e9, 0xff322f35,
                0xff948e9c, 0xff494551, 0xff000000, 0xff000000, 0xffcfbcff, 0xffcfbcff, 0xffdccdff,
                0xff381e72, 0xff6750a4, 0xffe0d2ff, 0xff6750a4, 0xffe9ddff, 0xffcfbcff, 0xff22005d,
                0xff4f378a, 0xffcdc0e9, 0xffded1fa, 0xff342b4b, 0xff4d4465, 0xffbfb2da, 0xffe9ddff,
                0xffcdc0e9, 0xff1f1635, 0xff4b4263, 0xffe7c365, 0xffffd979, 0xff3e2e00, 0xffc9a74d,
                0xff503d00, 0xffffdf93, 0xffe7c365, 0xff241a00, 0xff594400, 0xffffb4ab, 0xffffc7c0,
                0xff690005, 0xff93000a, 0xffffdad6,
            ],
        },
        Case {
            variant: Variant::Fidelity,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xfffe0000, 0xffdb3c2b, 0xff007bfc, 0xff8f706b, 0xff956d67, 0xffde3730, 0xfffff8f6,
                0xff2b1613, 0xfffff8f6, 0xffd5b0aa, 0xfffff8f6, 0xffffffff, 0xffffedea, 0xffffdad4,
                0xfff2ccc5, 0xffe4beb8, 0xff000000, 0xffffdad4, 0xff000000, 0xff422a27, 0xffffffff,
                0xff422420, 0xff63413b, 0xff000000, 0xff000000, 0xffc00100, 0xff600000, 0xffbb0100,
                0xffffffff, 0xff980100, 0xffffffff, 0xffffb4a8, 0xff980100, 0xff6d0100, 0xffffffff,
                0xffffffff, 0xff600000, 0xffb31e12, 0xffffffff, 0xff980100, 0xffffffff, 0xff980100,
                0xff6d0100, 0xffffffff, 0xffffffff, 0xff002a5f, 0xff0058b9, 0xffffffff, 0xff004796,
                0xffffffff, 0xff004796, 0xff00316c, 0xffffffff, 0xffffffff, 0xff600004, 0xff480002,
                0xffffffff, 0xff98000a, 0xffffffff,
            ],
        },
        Case {
            variant: Variant::Fidelity,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xfffe0000, 0xffdb3c2b, 0xff007bfc, 0xff8f706b, 0xff956d67, 0xffde3730, 0xff210e0b,
                0xffffdad4, 0xff210e0b, 0xff210e0b, 0xff654945, 0xff000000, 0xff2f1a17, 0xff422a27,
                0xff4e3531, 0xff5b403c, 0xffffffff, 0xff603e39, 0xffffffff, 0xffffdad4, 0xff000000,
                0xffffece9, 0xffe7b8b0, 0xff000000, 0xff000000, 0xffffb4a8, 0xffffece9, 0xffff816e,
                0xff000000, 0xffffaea1, 0xff220000, 0xff950100, 0xffffdad4, 0xffffb4a8, 0xff000000,
                0xff2d0000, 0xffffece9, 0xffff816e, 0xff000000, 0xffffaea1, 0xff220000, 0xffffdad4,
                0xffffb4a8, 0xff000000, 0xff2d0000, 0xffebf0ff, 0xff74a5ff, 0xff000000, 0xffa6c3ff,
                0xff000a21, 0xffd7e2ff, 0xffacc7ff, 0xff000000, 0xff00102c, 0xffffece9, 0xfffffeff,
                0xff000000, 0xffffaea4, 0xff220001,
            ],
        },
        Case {
            variant: Variant::Content,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff8069bf, 0xff7c7296, 0xff924274, 0xff7a767d, 0xff7a7582, 0xffde3730, 0xfffdf7ff,
                0xff1d1b20, 0xfffdf7ff, 0xffded8e0, 0xfffdf7ff, 0xffffffff, 0xfff8f2fa, 0xfff2ecf4,
                0xffece6ee, 0xffe6e0e9, 0xff1d1b20, 0xffe7e0ee, 0xff494551, 0xff322f35, 0xfff5eff7,
                0xff7a7582, 0xffcbc4d2, 0xff000000, 0xff000000, 0xff6750a4, 0xff4f378a, 0xff7159ae,
                0xffffffff, 0xff6750a4, 0xffe0d2ff, 0xffcfbcff, 0xffe9ddff, 0xffcfbcff, 0xff22005d,
                0xff4f378a, 0xff63597c, 0xff6d6386, 0xffffffff, 0xffe1d4fd, 0xff645a7d, 0xffe9ddff,
                0xffcdc0e9, 0xff1f1635, 0xff4b4263, 0xff762a5b, 0xff9d4b7e, 0xffffffff, 0xff924274,
                0xffffcae5, 0xffffd8ea, 0xffffaedb, 0xff3c002b, 0xff752a5b, 0xffba1a1a, 0xffac0c12,
                0xffffffff, 0xffffdad6, 0xff93000a,
            ],
        },
        Case {
            variant: Variant::Content,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff8069bf, 0xff7c7296, 0xff924274, 0xff7a767d, 0xff7a7582, 0xffde3730, 0xff141218,
                0xffe6e0e9, 0xff141218, 0xff141218, 0xff3b383e, 0xff0f0d13, 0xff1d1b20, 0xff211f24,
                0xff2b292f, 0xff36343a, 0xffe6e0e9, 0xff494551, 0xffcbc4d2, 0xffe6e0e9, 0xff322f35,
                0xff948e9c, 0xff494551, 0xff000000, 0xff000000, 0xffcfbcff, 0xffcfbcff, 0xffdccdff,
                0xff381e72, 0xff6750a4, 0xffe0d2ff, 0xff6750a4, 0xffe9ddff, 0xffcfbcff, 0xff22005d,
                0xff4f378a, 0xffcdc0e9, 0xffded1fa, 0xff342b4b, 0xff4d4465, 0xffbfb2da, 0xffe9ddff,
                0xffcdc0e9, 0xff1f1635, 0xff4b4263, 0xffffaedb, 0xffffc3e2, 0xff5a1243, 0xff924274,
                0xffffcae5, 0xffffd8ea, 0xffffaedb, 0xff3c002b, 0xff752a5b, 0xffffb4ab, 0xffffc7c0,
                0xff690005, 0xff93000a, 0xffffdad6,
            ],
        },
        Case {
            variant: Variant::Content,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xfffe0000, 0xffdb3c2b, 0xff0583c5, 0xff8f706b, 0xff956d67, 0xffde3730, 0xfffff8f6,
                0xff2b1613, 0xfffff8f6, 0xffd5b0aa, 0xfffff8f6, 0xffffffff, 0xffffedea, 0xffffdad4,
                0xfff2ccc5, 0xffe4beb8, 0xff000000, 0xffffdad4, 0xff000000, 0xff422a27, 0xffffffff,
                0xff422420, 0xff63413b, 0xff000000, 0xff000000, 0xffc00100, 0xff600000, 0xffbb0100,
                0xffffffff, 0xff980100, 0xffffffff, 0xffffb4a8, 0xff980100, 0xff6d0100, 0xffffffff,
                0xffffffff, 0xff600000, 0xffb31e12, 0xffffffff, 0xff980100, 0xffffffff, 0xff980100,
                0xff6d0100, 0xffffffff, 0xffffffff, 0xff002f4b, 0xff006093, 0xffffffff, 0xff004d77,
                0xffffffff, 0xff004d77, 0xff003654, 0xffffffff, 0xffffffff, 0xff600004, 0xff480002,
                0xffffffff, 0xff98000a, 0xffffffff,
            ],
        },
        Case {
            variant: Variant::Content,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xfffe0000, 0xffdb3c2b, 0xff0583c5, 0xff8f706b, 0xff956d67, 0xffde3730, 0xff210e0b,
                0xffffdad4, 0xff210e0b, 0xff210e0b, 0xff654945, 0xff000000, 0xff2f1a17, 0xff422a27,
                0xff4e3531, 0xff5b403c, 0xffffffff, 0xff603e39, 0xffffffff, 0xffffdad4, 0xff000000,
                0xffffece9, 0xffe7b8b0, 0xff000000, 0xff000000, 0xffffb4a8, 0xffffece9, 0xffff816e,
                0xff000000, 0xffffaea1, 0xff220000, 0xff950100, 0xffffdad4, 0xffffb4a8, 0xff000000,
                0xff2d0000, 0xffffece9, 0xffff816e, 0xff000000, 0xffffaea1, 0xff220000, 0xffffdad4,
                0xffffb4a8, 0xff000000, 0xff2d0000, 0xffe6f1ff, 0xff5cb8fd, 0xff000000, 0xff89c9ff,
                0xff000c18, 0xffcce5ff, 0xff92ccff, 0xff000000, 0xff001321, 0xffffece9, 0xfffffeff,
                0xff000000, 0xffffaea4, 0xff220001,
            ],
        },
        Case {
            variant: Variant::Rainbow,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff8069bf, 0xff7b748a, 0xff996a79, 0xff777777, 0xff777777, 0xffde3730, 0xfff9f9f9,
                0xff1b1b1b, 0xfff9f9f9, 0xffdadada, 0xfff9f9f9, 0xffffffff, 0xfff3f3f3, 0xffeeeeee,
                0xffe8e8e8, 0xffe2e2e2, 0xff1b1b1b, 0xffe2e2e2, 0xff474747, 0xff303030, 0xfff1f1f1,
                0xff777777, 0xffc6c6c6, 0xff000000, 0xff000000, 0xff6750a4, 0xff6750a4, 0xff7159ae,
                0xffffffff, 0xffe9ddff, 0xff4f378a, 0xffcfbcff, 0xffe9ddff, 0xffcfbcff, 0xff22005d,
                0xff4f378a, 0xff625b71, 0xff6b647a, 0xffffffff, 0xffe8def8, 0xff4a4458, 0xffe8def8,
                0xffcbc2db, 0xff1e192b, 0xff4a4458, 0xff7e5260, 0xff885b69, 0xffffffff, 0xffffd9e3,
                0xff633b48, 0xffffd9e3, 0xffefb8c8, 0xff31101d, 0xff633b48, 0xffba1a1a, 0xffac0c12,
                0xffffffff, 0xffffdad6, 0xff93000a,
            ],
        },
        Case {
            variant: Variant::Rainbow,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "UpstreamRoleGoldenData.kt",
            expected: [
                0xff8069bf, 0xff7b748a, 0xff996a79, 0xff777777, 0xff777777, 0xffde3730, 0xff131313,
                0xffe2e2e2, 0xff131313, 0xff131313, 0xff393939, 0xff0e0e0e, 0xff1b1b1b, 0xff1f1f1f,
                0xff2a2a2a, 0xff353535, 0xffe2e2e2, 0xff474747, 0xffc6c6c6, 0xffe2e2e2, 0xff303030,
                0xff919191, 0xff474747, 0xff000000, 0xff000000, 0xffcfbcff, 0xffcfbcff, 0xffdccdff,
                0xff381e72, 0xff4f378a, 0xffe9ddff, 0xff6750a4, 0xffe9ddff, 0xffcfbcff, 0xff22005d,
                0xff4f378a, 0xffcbc2db, 0xffe8def8, 0xff332d41, 0xff4a4458, 0xffe8def8, 0xffe8def8,
                0xffcbc2db, 0xff1e192b, 0xff4a4458, 0xffefb8c8, 0xfffec5d6, 0xff4a2532, 0xff633b48,
                0xffffd9e3, 0xffffd9e3, 0xffefb8c8, 0xff31101d, 0xff633b48, 0xffffb4ab, 0xffffc7c0,
                0xff690005, 0xff93000a, 0xffffdad6,
            ],
        },
        Case {
            variant: Variant::Rainbow,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "UpstreamRoleGoldenData.kt",
            expected: [
                0xffbb5a4b, 0xff926f69, 0xff8a7444, 0xff777777, 0xff777777, 0xffde3730, 0xfff9f9f9,
                0xff1b1b1b, 0xfff9f9f9, 0xffb9b9b9, 0xfff9f9f9, 0xffffffff, 0xfff1f1f1, 0xffe2e2e2,
                0xffd4d4d4, 0xffc6c6c6, 0xff000000, 0xffe2e2e2, 0xff000000, 0xff303030, 0xffffffff,
                0xff2c2c2c, 0xff494949, 0xff000000, 0xff000000, 0xff9c4235, 0xff591109, 0xff983f33,
                0xffffffff, 0xff802e23, 0xffffffff, 0xffffb4a8, 0xff802e23, 0xff62170f, 0xffffffff,
                0xffffffff, 0xff3f2521, 0xff74544e, 0xffffffff, 0xff60423d, 0xffffffff, 0xff60423d,
                0xff472c27, 0xffffffff, 0xffffffff, 0xff392a01, 0xff6d592b, 0xffffffff, 0xff59471b,
                0xffffffff, 0xff59471b, 0xff403006, 0xffffffff, 0xffffffff, 0xff600004, 0xff480002,
                0xffffffff, 0xff98000a, 0xffffffff,
            ],
        },
        Case {
            variant: Variant::Rainbow,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xffbb5a4b, 0xff926f69, 0xff8a7444, 0xff777777, 0xff777777, 0xffde3730, 0xff131313,
                0xffe2e2e2, 0xff131313, 0xff131313, 0xff505050, 0xff000000, 0xff1f1f1f, 0xff303030,
                0xff3b3b3b, 0xff474747, 0xffffffff, 0xff474747, 0xffffffff, 0xffe2e2e2, 0xff000000,
                0xfff0f0f0, 0xffc2c2c2, 0xff000000, 0xff000000, 0xffffb4a8, 0xffffece9, 0xffff8f7d,
                0xff000000, 0xffffaea1, 0xff220000, 0xff7f2c22, 0xffffdad4, 0xffffb4a8, 0xff000000,
                0xff2d0000, 0xffffece9, 0xfff0c5be, 0xff000000, 0xffe3b9b2, 0xff190604, 0xffffdad4,
                0xffe7bdb6, 0xff000000, 0xff200b08, 0xffffeed0, 0xffefd49b, 0xff000000, 0xffdac089,
                0xff110a00, 0xfffbdfa6, 0xffdec48c, 0xff000000, 0xff181000, 0xffffece9, 0xfffffeff,
                0xff000000, 0xffffaea4, 0xff220001,
            ],
        },
        Case {
            variant: Variant::FruitSalad,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff247cbb, 0xff4b7ba7, 0xff7e6ea9, 0xff7a7582, 0xff7b748a, 0xffde3730, 0xfffdf7ff,
                0xff1d1a24, 0xfffdf7ff, 0xffded7e6, 0xfffdf7ff, 0xffffffff, 0xfff8f1ff, 0xfff2ebfa,
                0xffede5f4, 0xffe7e0ef, 0xff1d1a24, 0xffe8def8, 0xff4a4458, 0xff322f3a, 0xfff5eefd,
                0xff7b748a, 0xffcbc2db, 0xff000000, 0xff000000, 0xff00639c, 0xff00639c, 0xff006dab,
                0xffffffff, 0xffcee5ff, 0xff004a77, 0xff97cbff, 0xffcee5ff, 0xff97cbff, 0xff001d33,
                0xff004a77, 0xff30628c, 0xff3b6c96, 0xffffffff, 0xffcee5ff, 0xff104a73, 0xffcee5ff,
                0xff9ccbfb, 0xff001d33, 0xff104a73, 0xff65558f, 0xff6e5f99, 0xffffffff, 0xffe9ddff,
                0xff4d3d75, 0xffe9ddff, 0xffcfbdfe, 0xff201047, 0xff4d3d75, 0xffba1a1a, 0xffac0c12,
                0xffffffff, 0xffffdad6, 0xff93000a,
            ],
        },
        Case {
            variant: Variant::FruitSalad,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff247cbb, 0xff4b7ba7, 0xff7e6ea9, 0xff7a7582, 0xff7b748a, 0xffde3730, 0xff15121c,
                0xffe7e0ef, 0xff15121c, 0xff15121c, 0xff3b3743, 0xff0f0d16, 0xff1d1a24, 0xff211e28,
                0xff2c2833, 0xff37333e, 0xffe7e0ef, 0xff4a4458, 0xffcbc2db, 0xffe7e0ef, 0xff322f3a,
                0xff958da4, 0xff4a4458, 0xff000000, 0xff000000, 0xff97cbff, 0xff97cbff, 0xffb4d8ff,
                0xff003354, 0xff004a77, 0xffcee5ff, 0xff00639c, 0xffcee5ff, 0xff97cbff, 0xff001d33,
                0xff004a77, 0xff9ccbfb, 0xffb4d8ff, 0xff003354, 0xff104a73, 0xffcee5ff, 0xffcee5ff,
                0xff9ccbfb, 0xff001d33, 0xff104a73, 0xffcfbdfe, 0xffdccdff, 0xff36275d, 0xff4d3d75,
                0xffe9ddff, 0xffe9ddff, 0xffcfbdfe, 0xff201047, 0xff4d3d75, 0xffffb4ab, 0xffffc7c0,
                0xff690005, 0xff93000a, 0xffffdad6,
            ],
        },
        Case {
            variant: Variant::FruitSalad,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xffa95c9b, 0xff9d6591, 0xffad6256, 0xff89726e, 0xff926f69, 0xffde3730, 0xfffff8f6,
                0xff271815, 0xfffff8f6, 0xffcdb3af, 0xfffff8f6, 0xffffffff, 0xffffedea, 0xfff9dcd8,
                0xffeaceca, 0xffdcc0bc, 0xff000000, 0xffffdad4, 0xff000000, 0xff3d2c29, 0xffffffff,
                0xff3f2521, 0xff60423d, 0xff000000, 0xff000000, 0xff8c4381, 0xff510d4b, 0xff89407e,
                0xffffffff, 0xff742e6a, 0xffffffff, 0xffffaced, 0xff742e6a, 0xff591552, 0xffffffff,
                0xffffffff, 0xff481a42, 0xff7e4a74, 0xffffffff, 0xff693761, 0xffffffff, 0xff693761,
                0xff502149, 0xffffffff, 0xffffffff, 0xff511a13, 0xff8c483d, 0xffffffff, 0xff76362d,
                0xffffffff, 0xff76362d, 0xff592018, 0xffffffff, 0xffffffff, 0xff600004, 0xff480002,
                0xffffffff, 0xff98000a, 0xffffffff,
            ],
        },
        Case {
            variant: Variant::FruitSalad,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xffa95c9b, 0xff9d6591, 0xffad6256, 0xff89726e, 0xff926f69, 0xffde3730, 0xff1e100d,
                0xfff9dcd8, 0xff1e100d, 0xff1e100d, 0xff5f4b48, 0xff000000, 0xff2b1c19, 0xff3d2c29,
                0xff493734, 0xff55423f, 0xffffffff, 0xff5d3f3b, 0xffffffff, 0xfff9dcd8, 0xff000000,
                0xffffece9, 0xffe3b9b2, 0xff000000, 0xff000000, 0xffffaced, 0xffffeaf6, 0xfffca4e9,
                0xff000000, 0xfffda6eb, 0xff1d001b, 0xff722d69, 0xffffd7f2, 0xffffaced, 0xff000000,
                0xff270024, 0xffffeaf6, 0xfff0b0e1, 0xff000000, 0xffefafdf, 0xff1d001b, 0xffffd7f2,
                0xfff3b2e3, 0xff000000, 0xff270024, 0xffffece9, 0xfffda597, 0xff000000, 0xffffaea1,
                0xff220000, 0xffffdad4, 0xffffb4a8, 0xff000000, 0xff2c0101, 0xffffece9, 0xfffffeff,
                0xff000000, 0xffffaea4, 0xff220001,
            ],
        },
        Case {
            variant: Variant::Monochrome,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xffde3730, 0xfff9f9f9,
                0xff1b1b1b, 0xfff9f9f9, 0xffdadada, 0xfff9f9f9, 0xffffffff, 0xfff3f3f3, 0xffeeeeee,
                0xffe8e8e8, 0xffe2e2e2, 0xff1b1b1b, 0xffe2e2e2, 0xff474747, 0xff303030, 0xfff1f1f1,
                0xff777777, 0xffc6c6c6, 0xff000000, 0xff000000, 0xff5e5e5e, 0xff000000, 0xff686868,
                0xffe2e2e2, 0xff3b3b3b, 0xffffffff, 0xffc6c6c6, 0xff5e5e5e, 0xff474747, 0xffffffff,
                0xffe2e2e2, 0xff5e5e5e, 0xff686868, 0xffffffff, 0xffd4d4d4, 0xff1b1b1b, 0xffc6c6c6,
                0xffababab, 0xff1b1b1b, 0xff3b3b3b, 0xff3b3b3b, 0xff686868, 0xffe2e2e2, 0xff747474,
                0xffffffff, 0xff5e5e5e, 0xff474747, 0xffffffff, 0xffe2e2e2, 0xffba1a1a, 0xffac0c12,
                0xffffffff, 0xffffdad6, 0xff410002,
            ],
        },
        Case {
            variant: Variant::Monochrome,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 0.0,
            platform: Platform::Phone,
            seeds: &[0xff6750a4],
            source: "java-dump",
            expected: [
                0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xffde3730, 0xff131313,
                0xffe2e2e2, 0xff131313, 0xff131313, 0xff393939, 0xff0e0e0e, 0xff1b1b1b, 0xff1f1f1f,
                0xff2a2a2a, 0xff353535, 0xffe2e2e2, 0xff474747, 0xffc6c6c6, 0xffe2e2e2, 0xff303030,
                0xff919191, 0xff474747, 0xff000000, 0xff000000, 0xffc6c6c6, 0xffffffff, 0xffffffff,
                0xff1b1b1b, 0xffd4d4d4, 0xff000000, 0xff5e5e5e, 0xff5e5e5e, 0xff474747, 0xffffffff,
                0xffe2e2e2, 0xffc6c6c6, 0xffe2e2e2, 0xff1b1b1b, 0xff474747, 0xffe2e2e2, 0xffc6c6c6,
                0xffababab, 0xff1b1b1b, 0xff3b3b3b, 0xffe2e2e2, 0xffffffff, 0xff1b1b1b, 0xff919191,
                0xff000000, 0xff5e5e5e, 0xff474747, 0xffffffff, 0xffe2e2e2, 0xffffb4ab, 0xffffc7c0,
                0xff690005, 0xff93000a, 0xffffdad6,
            ],
        },
        Case {
            variant: Variant::Monochrome,
            spec: SpecVersion::Spec2021,
            is_dark: false,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xffde3730, 0xfff9f9f9,
                0xff1b1b1b, 0xfff9f9f9, 0xffb9b9b9, 0xfff9f9f9, 0xffffffff, 0xfff1f1f1, 0xffe2e2e2,
                0xffd4d4d4, 0xffc6c6c6, 0xff000000, 0xffe2e2e2, 0xff000000, 0xff303030, 0xffffffff,
                0xff2c2c2c, 0xff494949, 0xff000000, 0xff000000, 0xff5e5e5e, 0xff000000, 0xff5b5b5b,
                0xffffffff, 0xff3b3b3b, 0xffffffff, 0xffc6c6c6, 0xff494949, 0xff333333, 0xffffffff,
                0xffffffff, 0xff2c2c2c, 0xff5b5b5b, 0xffffffff, 0xff494949, 0xffffffff, 0xff494949,
                0xff333333, 0xffffffff, 0xffffffff, 0xff2c2c2c, 0xff5b5b5b, 0xffffffff, 0xff494949,
                0xffffffff, 0xff494949, 0xff333333, 0xffffffff, 0xffffffff, 0xff600004, 0xff480002,
                0xffffffff, 0xff98000a, 0xffffffff,
            ],
        },
        Case {
            variant: Variant::Monochrome,
            spec: SpecVersion::Spec2021,
            is_dark: true,
            contrast: 1.0,
            platform: Platform::Watch,
            seeds: &[0xffff0000, 0xff3498db],
            source: "java-dump",
            expected: [
                0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xff777777, 0xffde3730, 0xff131313,
                0xffe2e2e2, 0xff131313, 0xff131313, 0xff505050, 0xff000000, 0xff1f1f1f, 0xff303030,
                0xff3b3b3b, 0xff474747, 0xffffffff, 0xff474747, 0xffffffff, 0xffe2e2e2, 0xff000000,
                0xfff0f0f0, 0xffc2c2c2, 0xff000000, 0xff000000, 0xffc6c6c6, 0xffffffff, 0xfff1f1f1,
                0xff000000, 0xffd4d4d4, 0xff000000, 0xff484848, 0xffdedede, 0xffc2c2c2, 0xff000000,
                0xff0b0b0b, 0xfff0f0f0, 0xffd4d4d4, 0xff000000, 0xffc2c2c2, 0xff0b0b0b, 0xffdedede,
                0xffc2c2c2, 0xff000000, 0xff0b0b0b, 0xfff0f0f0, 0xfff1f1f1, 0xff000000, 0xffc2c2c2,
                0xff000000, 0xffdedede, 0xffc2c2c2, 0xff000000, 0xff0b0b0b, 0xffffece9, 0xfffffeff,
                0xff000000, 0xffffaea4, 0xff220001,
            ],
        },
    ];
}
