//! Metrolist theme data and pure theme logic, ported from the Kotlin original.
//!
//! Sources (repo working tree, branch `feat/rust-rewrite`, HEAD
//! `2b4ce69f3a15155f0dae1b23c81f3f251490d2c6`):
//!
//! - `shared/src/commonMain/kotlin/com/metrolist/shared/ui/theme/MdSpacing.kt`:
//!   the six spacing steps.
//! - `shared/src/commonMain/kotlin/com/metrolist/shared/ui/theme/Shapes.kt`:
//!   `MetrolistShapes`, `ComponentShapes`, `gridCellShape()`/`gridCellInset()`.
//! - `shared/src/commonMain/kotlin/com/metrolist/shared/ui/theme/Typography.kt`:
//!   `MetrolistTypography` with its 15 text styles.
//! - `shared/src/commonMain/kotlin/com/metrolist/shared/ui/theme/CommonTheme.kt`:
//!   `resolvePaletteStyle`, `dynamicArtworkPaletteStyle`, `ColorScheme.pureBlack()`,
//!   the seed validation and contrast-level sanitization from `themeColorScheme`,
//!   and `DefaultThemeColor`/`ArtworkFallbackSeedColor`.
//! - `shared/src/commonMain/kotlin/com/metrolist/shared/ui/theme/ColorSchemeLegibility.kt`:
//!   `isLegible`, `orIfIllegible`, `contrastRatio`, `isOpaqueAndFinite`.
//! - `shared/src/commonMain/kotlin/com/metrolist/shared/settings/SettingEnums.kt`:
//!   the `ThemePaletteStyle` enum (9 values).
//! - androidx compose ui-graphics, `androidx-main` branch (fetched 2027-01-01):
//!   `Color.kt` (`Color.luminance()`, channel accessors), `colorspace/Rgb.kt`,
//!   `colorspace/ColorSpace.kt` (`response()`), `colorspace/ColorSpaces.kt`
//!   (`SrgbTransferParameters`) for the exact relative-luminance semantics.
//! - `jordond/MaterialKolor`, `main` branch (fetched 2027-01-01; the repo pins
//!   material-kolor 6.1.0 in `gradle/libs.versions.toml`):
//!   `material-kolor-core/src/commonMain/kotlin/com/materialkolor/PaletteStyle.kt`
//!   for the nine `PaletteStyle` values.
//!
//! # Ported API
//!
//! - [`Color`]: minimal 8-bit sRGB ARGB color with the Compose channel/luminance
//!   semantics, plus [`contrast_ratio`], [`MIN_TEXT_CONTRAST`] and
//!   [`MIN_CONTROL_CONTRAST`] from `ColorSchemeLegibility.kt`.
//! - [`spacing`]: the `MdSpacing` steps in dp.
//! - [`ShapeRadii`], [`METROLIST_SHAPE_RADII`], [`GRID_CELL_INSET`]: all corner
//!   radii in dp.
//! - [`TextStyle`], [`FontWeight`], [`MetrolistTypography`], [`METROLIST_TYPOGRAPHY`]:
//!   the 15 text styles (sp).
//! - [`ThemePaletteStyle`], [`PaletteStyle`], [`resolve_palette_style`],
//!   [`dynamic_artwork_palette_style`]: palette-style resolution including the
//!   `DYNAMIC` branches.
//! - [`ColorSchemeRoles`]: the 19 color roles touched by pure black and/or the
//!   legibility check, with [`ColorSchemeRoles::pure_black`],
//!   [`ColorSchemeRoles::is_legible`] and [`ColorSchemeRoles::or_if_illegible`];
//!   [`PURE_BLACK_ROLES`] lists the pure-black roles.
//! - [`validate_seed`], [`sanitize_contrast`]: the input sanitization from
//!   `themeColorScheme`.
//!
//! # Documented deviations from the Kotlin original
//!
//! - [`Color`] stores packed 8-bit sRGB ARGB (`u32`), like Compose's
//!   `Color(color: Long)`/`toArgb()`. Compose `Color` can also hold arbitrary
//!   (even non-finite) float channels via its half-float packing (e.g. the
//!   `Color(value = ULong)` path in `parseThemeSeedColor`); that is not
//!   representable here. Consequently the `DefaultThemeColor` fallback branch of
//!   [`validate_seed`] is defensive only: every [`Color`] built via
//!   [`Color::from_argb`] has finite channels, so the alpha=1 retry always
//!   succeeds. Callers that receive colors from float sources (e.g. the parallel
//!   color-math slice) must sanitize them before constructing a [`Color`].
//! - [`Color::luminance`] reproduces androidx `Color.luminance()` exactly:
//!   per-channel sRGB EOTF in `f64` (input clamped to `[0, 1]`, power branch for
//!   `x >= 0.04045` with the precomputed constants `a = 1/1.055`,
//!   `b = 0.055/1.055`, `c = 1/12.92`, gamma 2.4), WCAG weighted sum in `f64`,
//!   rounded to `f32`, clamped to `[0, 1]`. The `pow` itself may differ from
//!   Kotlin's `Math.pow` by up to 1 ulp (different libm); the final `f32`
//!   rounding absorbs this except in pathological ties.
//! - `dynamicArtworkPaletteStyle` is parameterized: the HCT chroma (Kotlin:
//!   `Hct.fromInt(seedColor.toArgb()).chroma`) comes from the parallel
//!   color-math slice, and the fallback-seed check (Kotlin:
//!   `seedColor == ArtworkFallbackSeedColor`) is passed as `is_fallback_seed`;
//!   [`is_artwork_fallback_seed`] performs that comparison. In
//!   [`resolve_palette_style`] `chroma` is an `Option` because it is only
//!   consulted for `DYNAMIC` + artwork seeds; `None` is treated as `0.0`
//!   (→ [`PaletteStyle::Neutral`]).
//! - `MetrolistShapes.largeIncreased`/`extraLargeIncreased`/`extraExtraLarge`
//!   are not ported: the Kotlin code only applies `.morphSafe()` to them and
//!   keeps the Material-3 library defaults, so they are not Metrolist-defined
//!   data. `morphSafe()` itself works around a Compose shape-morphing bug
//!   (negative corner radii from spring overflow) and has no meaning outside
//!   Compose.
//! - `ComponentShapes.BottomSheetShape` rounds only the top corners; this is
//!   represented by [`ShapeRadii::bottom_sheet_top`] (the bottom corners stay
//!   square).
//! - Typography ports only the style metrics; font family and locale list are
//!   Compose runtime concerns. [`FontWeight`] contains only the four weights
//!   `Typography.kt` uses.
//! - Enum variant names use Rust CamelCase; the Kotlin names are
//!   `SCREAMING_CASE` (`ThemePaletteStyle.TONAL_SPOT` =
//!   [`ThemePaletteStyle::TonalSpot`], ...). [`PaletteStyle`] mirrors all nine
//!   material-kolor values including `Fidelity`, which
//!   [`resolve_palette_style`] never returns — exactly like the original.
//! - Not ported (other slices): `parseThemeSeedColor`,
//!   `resolveThemeSeedColor`, the scheme generation of `themeColorScheme`,
//!   `selectArtworkSeedColor`, `shouldUseSystemDynamicColors`, and the
//!   composable theme wrappers. In the original, `pureBlack()` is applied only
//!   when `darkTheme && pureBlack`; that condition is caller logic, the
//!   transformation itself is [`ColorSchemeRoles::pure_black`].
//! - Legibility tests cannot hit contrast ratios of exactly 4.0/2.5: with
//!   `f32` luminances (granularity ~1.5e-8 near 0.15) the `f64` division
//!   `(max + 0.05) / (min + 0.05)` lands on exactly 4.0/2.5 only within a
//!   ~4e-16-wide rounding window, which no 8-bit sRGB color pair reaches (this
//!   holds for the Kotlin original too). The tests pin both sides of each
//!   threshold with the nearest constructible ratios instead.

/// Default seed color of `CommonTheme.kt` (`DefaultThemeColor = Color(0xFF6750A4)`).
pub const DEFAULT_THEME_COLOR: Color = Color::from_argb(0xFF6750A4);

/// Official material-color-utilities Score fallback (Google Blue) from
/// `CommonTheme.kt` (`ArtworkFallbackSeedColor = Color(0xFF4285F4)`), used when
/// the artwork has no usable colour.
pub const ARTWORK_FALLBACK_SEED_COLOR: Color = Color::from_argb(0xFF4285F4);

/// Minimum WCAG contrast ratio for text roles in `ColorSchemeLegibility.kt`
/// (`MIN_TEXT_CONTRAST = 4.0`).
pub const MIN_TEXT_CONTRAST: f64 = 4.0;

/// Minimum WCAG contrast ratio for control roles in `ColorSchemeLegibility.kt`
/// (`MIN_CONTROL_CONTRAST = 2.5`).
pub const MIN_CONTROL_CONTRAST: f64 = 2.5;

/// Minimal sRGB color, mirroring the semantics of Compose's 8-bit packed
/// `Color` (`Color(color: Long)` / `toArgb()`): channels are decoded as
/// `byte / 255.0` into `f32`, exactly like androidx (`Color.kt`).
///
/// Compose `Color` can additionally hold arbitrary float channels (wide gamut,
/// half-float packing); this type deliberately does not — see the module
/// docs for the consequences on seed validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    /// Packed 8-bit sRGB ARGB: alpha in bits 24..32, red 16..24, green 8..16,
    /// blue 0..8.
    pub argb: u32,
}

impl Color {
    /// Opaque black (`Color.Black` in Compose).
    pub const BLACK: Color = Color::from_argb(0xFF000000);

    /// Opaque white.
    pub const WHITE: Color = Color::from_argb(0xFFFFFFFF);

    /// Creates a color from packed 8-bit sRGB ARGB.
    pub const fn from_argb(argb: u32) -> Color {
        Color { argb }
    }

    /// Returns the packed 8-bit sRGB ARGB value (Compose `toArgb()` for
    /// sRGB colors).
    pub const fn to_argb(&self) -> u32 {
        self.argb
    }

    /// Alpha channel as `f32` in `0.0..=1.0` (`byte / 255.0`).
    pub fn alpha(&self) -> f32 {
        ((self.argb >> 24) & 0xFF) as f32 / 255.0
    }

    /// Red channel as `f32` in `0.0..=1.0` (`byte / 255.0`).
    pub fn red(&self) -> f32 {
        ((self.argb >> 16) & 0xFF) as f32 / 255.0
    }

    /// Green channel as `f32` in `0.0..=1.0` (`byte / 255.0`).
    pub fn green(&self) -> f32 {
        ((self.argb >> 8) & 0xFF) as f32 / 255.0
    }

    /// Blue channel as `f32` in `0.0..=1.0` (`byte / 255.0`).
    pub fn blue(&self) -> f32 {
        (self.argb & 0xFF) as f32 / 255.0
    }

    /// Returns a copy with the alpha channel replaced. `alpha` is clamped to
    /// `0.0..=1.0` and scaled to the 8-bit channel with round-to-nearest;
    /// non-finite values saturate to 0.
    pub fn with_alpha(&self, alpha: f32) -> Color {
        let a = if alpha.is_finite() {
            (alpha.clamp(0.0, 1.0) * 255.0).round() as u32
        } else {
            0
        };
        Color::from_argb((self.argb & 0x00FF_FFFF) | (a << 24))
    }

    /// `true` when the color is fully opaque and all channels are finite
    /// (Kotlin: `Color.isOpaqueAndFinite()` in `ColorSchemeLegibility.kt`:
    /// `alpha >= 1f && red.isFinite() && green.isFinite() && blue.isFinite()`).
    ///
    /// With 8-bit ARGB storage the channel finiteness checks always hold; they
    /// are kept to mirror the original condition structurally.
    pub fn is_opaque_and_finite(&self) -> bool {
        self.alpha() >= 1.0
            && self.red().is_finite()
            && self.green().is_finite()
            && self.blue().is_finite()
    }

    /// Relative luminance per WCAG 2.0, reproducing androidx
    /// `Color.luminance()` exactly: each sRGB channel is linearized with the
    /// sRGB EOTF in `f64`, the channels are weighted `0.2126/0.7152/0.0722` in
    /// `f64`, the sum is rounded to `f32` and clamped to `0.0..=1.0`.
    pub fn luminance(&self) -> f32 {
        let r = srgb_eotf(self.red() as f64);
        let g = srgb_eotf(self.green() as f64);
        let b = srgb_eotf(self.blue() as f64);
        let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        (l as f32).clamp(0.0, 1.0)
    }
}

/// sRGB electro-optical transfer function exactly as androidx computes it for
/// `ColorSpaces.Srgb` (`Rgb.eotfFunc` built from
/// `TransferParameters(2.4, 1/1.055, 0.055/1.055, 1/12.92, 0.04045)` via
/// `response(x, a, b, c, d, g)` in `ColorSpace.kt`): the input is coerced to
/// `[0, 1]`, then `if (x >= d) (a*x + b)^g else c*x`, all in `f64`.
fn srgb_eotf(x: f64) -> f64 {
    let a = 1.0f64 / 1.055;
    let b = 0.055f64 / 1.055;
    let c = 1.0f64 / 12.92;
    let d = 0.04045f64;
    let gamma = 2.4f64;
    let x = x.clamp(0.0, 1.0);
    if x >= d {
        (a * x + b).powf(gamma)
    } else {
        c * x
    }
}

/// WCAG contrast ratio between two colors (Kotlin: `contrastRatio` in
/// `ColorSchemeLegibility.kt`): `(max + 0.05) / (min + 0.05)` over the
/// relative luminances, computed in `f64` from the `f32` luminances exactly
/// like the original (`luminance().toDouble()`).
pub fn contrast_ratio(first: Color, second: Color) -> f64 {
    let a = first.luminance() as f64;
    let b = second.luminance() as f64;
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Spacing steps from `MdSpacing.kt`, in dp.
pub mod spacing {
    /// `MdSpacing.xxs` (4 dp).
    pub const XXS: f32 = 4.0;
    /// `MdSpacing.xs` (8 dp).
    pub const XS: f32 = 8.0;
    /// `MdSpacing.sm` (16 dp).
    pub const SM: f32 = 16.0;
    /// `MdSpacing.md` (24 dp).
    pub const MD: f32 = 24.0;
    /// `MdSpacing.lg` (32 dp).
    pub const LG: f32 = 32.0;
    /// `MdSpacing.xl` (48 dp).
    pub const XL: f32 = 48.0;
}

/// All corner radii defined by `Shapes.kt` (`MetrolistShapes`,
/// `ComponentShapes`, `gridCellShape()`), in dp.
///
/// The Kotlin `MetrolistShapes` additionally applies `.morphSafe()` to every
/// radius; that Compose-specific workaround (negative corners during shape
/// morphing) is not ported, the radii themselves are the contract.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapeRadii {
    /// `MetrolistShapes.extraSmall` (16 dp).
    pub extra_small: f32,
    /// `MetrolistShapes.small` (20 dp).
    pub small: f32,
    /// `MetrolistShapes.medium` (24 dp).
    pub medium: f32,
    /// `MetrolistShapes.large` (28 dp).
    pub large: f32,
    /// `MetrolistShapes.extraLarge` (32 dp).
    pub extra_large: f32,
    /// `ComponentShapes.CardShape` (20 dp).
    pub card: f32,
    /// `ComponentShapes.BottomSheetShape` top corners (32 dp); the bottom
    /// corners stay square in the original.
    pub bottom_sheet_top: f32,
    /// `ComponentShapes.SmallThumbnailShape` (8 dp).
    pub small_thumbnail: f32,
    /// `ComponentShapes.ThumbnailShape` (12 dp).
    pub thumbnail: f32,
    /// `ComponentShapes.AlbumArtShape` (32 dp).
    pub album_art: f32,
    /// `ComponentShapes.MenuExteriorShape` (28 dp).
    pub menu_exterior: f32,
    /// `ComponentShapes.MenuGroupShape` (20 dp).
    pub menu_group: f32,
    /// `ComponentShapes.MenuItemShape` (8 dp).
    pub menu_item: f32,
    /// `ComponentShapes.SearchExteriorCornerRadius` (24 dp).
    pub search_exterior: f32,
    /// `ComponentShapes.SearchItemCornerRadius` (6 dp).
    pub search_item: f32,
    /// `gridCellShape()` (12 dp; reuses the enhanced thumbnail shape).
    pub grid_cell: f32,
}

/// The radii of `Shapes.kt` (`METROLIST_SHAPE_RADII`).
pub const METROLIST_SHAPE_RADII: ShapeRadii = ShapeRadii {
    extra_small: 16.0,
    small: 20.0,
    medium: 24.0,
    large: 28.0,
    extra_large: 32.0,
    card: 20.0,
    bottom_sheet_top: 32.0,
    small_thumbnail: 8.0,
    thumbnail: 12.0,
    album_art: 32.0,
    menu_exterior: 28.0,
    menu_group: 20.0,
    menu_item: 8.0,
    search_exterior: 24.0,
    search_item: 6.0,
    grid_cell: 12.0,
};

/// `gridCellInset()` from `Shapes.kt` (4 dp).
pub const GRID_CELL_INSET: f32 = 4.0;

/// Font weight of a text style. Contains only the weights used by
/// `Typography.kt`; the numeric values are the Compose `FontWeight` defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontWeight {
    /// `FontWeight.Normal` (400).
    Normal,
    /// `FontWeight.Medium` (500).
    Medium,
    /// `FontWeight.SemiBold` (600).
    SemiBold,
    /// `FontWeight.Bold` (700).
    Bold,
}

impl FontWeight {
    /// The numeric weight value (Compose `FontWeight.weight`).
    pub const fn value(self) -> u16 {
        match self {
            FontWeight::Normal => 400,
            FontWeight::Medium => 500,
            FontWeight::SemiBold => 600,
            FontWeight::Bold => 700,
        }
    }
}

/// Text style metrics of one `MetrolistTypography` style, in sp
/// (font family and locale list are Compose runtime concerns and not ported).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// `fontSize` in sp.
    pub font_size: f32,
    /// `lineHeight` in sp.
    pub line_height: f32,
    /// `letterSpacing` in sp.
    pub letter_spacing: f32,
    /// `fontWeight`.
    pub weight: FontWeight,
}

/// The 15 text styles of `MetrolistTypography` (`Typography.kt`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetrolistTypography {
    /// `displayLarge`: 57/64/-0.25 sp, Bold.
    pub display_large: TextStyle,
    /// `displayMedium`: 45/52/0 sp, Bold.
    pub display_medium: TextStyle,
    /// `displaySmall`: 36/44/0 sp, Bold.
    pub display_small: TextStyle,
    /// `headlineLarge`: 32/40/0 sp, Bold.
    pub headline_large: TextStyle,
    /// `headlineMedium`: 28/36/0 sp, Bold.
    pub headline_medium: TextStyle,
    /// `headlineSmall`: 24/32/0 sp, Bold.
    pub headline_small: TextStyle,
    /// `titleLarge`: 22/28/0 sp, SemiBold.
    pub title_large: TextStyle,
    /// `titleMedium`: 16/24/0.15 sp, SemiBold.
    pub title_medium: TextStyle,
    /// `titleSmall`: 14/20/0.1 sp, SemiBold.
    pub title_small: TextStyle,
    /// `bodyLarge`: 16/24/0.5 sp, Normal.
    pub body_large: TextStyle,
    /// `bodyMedium`: 14/20/0.25 sp, Normal.
    pub body_medium: TextStyle,
    /// `bodySmall`: 12/16/0.4 sp, Normal.
    pub body_small: TextStyle,
    /// `labelLarge`: 14/20/0.1 sp, Medium.
    pub label_large: TextStyle,
    /// `labelMedium`: 12/16/0.5 sp, Medium.
    pub label_medium: TextStyle,
    /// `labelSmall`: 11/16/0.5 sp, Medium.
    pub label_small: TextStyle,
}

/// The typography of `Typography.kt` (`MetrolistTypography()`).
pub const METROLIST_TYPOGRAPHY: MetrolistTypography = MetrolistTypography {
    display_large: TextStyle {
        font_size: 57.0,
        line_height: 64.0,
        letter_spacing: -0.25,
        weight: FontWeight::Bold,
    },
    display_medium: TextStyle {
        font_size: 45.0,
        line_height: 52.0,
        letter_spacing: 0.0,
        weight: FontWeight::Bold,
    },
    display_small: TextStyle {
        font_size: 36.0,
        line_height: 44.0,
        letter_spacing: 0.0,
        weight: FontWeight::Bold,
    },
    headline_large: TextStyle {
        font_size: 32.0,
        line_height: 40.0,
        letter_spacing: 0.0,
        weight: FontWeight::Bold,
    },
    headline_medium: TextStyle {
        font_size: 28.0,
        line_height: 36.0,
        letter_spacing: 0.0,
        weight: FontWeight::Bold,
    },
    headline_small: TextStyle {
        font_size: 24.0,
        line_height: 32.0,
        letter_spacing: 0.0,
        weight: FontWeight::Bold,
    },
    title_large: TextStyle {
        font_size: 22.0,
        line_height: 28.0,
        letter_spacing: 0.0,
        weight: FontWeight::SemiBold,
    },
    title_medium: TextStyle {
        font_size: 16.0,
        line_height: 24.0,
        letter_spacing: 0.15,
        weight: FontWeight::SemiBold,
    },
    title_small: TextStyle {
        font_size: 14.0,
        line_height: 20.0,
        letter_spacing: 0.1,
        weight: FontWeight::SemiBold,
    },
    body_large: TextStyle {
        font_size: 16.0,
        line_height: 24.0,
        letter_spacing: 0.5,
        weight: FontWeight::Normal,
    },
    body_medium: TextStyle {
        font_size: 14.0,
        line_height: 20.0,
        letter_spacing: 0.25,
        weight: FontWeight::Normal,
    },
    body_small: TextStyle {
        font_size: 12.0,
        line_height: 16.0,
        letter_spacing: 0.4,
        weight: FontWeight::Normal,
    },
    label_large: TextStyle {
        font_size: 14.0,
        line_height: 20.0,
        letter_spacing: 0.1,
        weight: FontWeight::Medium,
    },
    label_medium: TextStyle {
        font_size: 12.0,
        line_height: 16.0,
        letter_spacing: 0.5,
        weight: FontWeight::Medium,
    },
    label_small: TextStyle {
        font_size: 11.0,
        line_height: 16.0,
        letter_spacing: 0.5,
        weight: FontWeight::Medium,
    },
};

/// The user-facing palette style setting (`ThemePaletteStyle` in
/// `SettingEnums.kt`; Kotlin names are `SCREAMING_CASE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemePaletteStyle {
    /// `TONAL_SPOT`.
    TonalSpot,
    /// `VIBRANT`.
    Vibrant,
    /// `EXPRESSIVE`.
    Expressive,
    /// `RAINBOW`.
    Rainbow,
    /// `FRUIT_SALAD`.
    FruitSalad,
    /// `MONOCHROME`.
    Monochrome,
    /// `NEUTRAL`.
    Neutral,
    /// `CONTENT`.
    Content,
    /// `DYNAMIC`: resolved at runtime from the seed (see
    /// [`resolve_palette_style`]).
    Dynamic,
}

/// The material-kolor `PaletteStyle` values (nine data objects in
/// `com.materialkolor.PaletteStyle`). `Fidelity` exists in material-kolor but
/// is never produced by [`resolve_palette_style`], exactly like the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteStyle {
    /// `TonalSpot`.
    TonalSpot,
    /// `Neutral`.
    Neutral,
    /// `Vibrant`.
    Vibrant,
    /// `Expressive`.
    Expressive,
    /// `Rainbow`.
    Rainbow,
    /// `FruitSalad`.
    FruitSalad,
    /// `Monochrome`.
    Monochrome,
    /// `Fidelity` (never returned by [`resolve_palette_style`]).
    Fidelity,
    /// `Content`.
    Content,
}

/// Maps a [`ThemePaletteStyle`] to a material-kolor [`PaletteStyle`]
/// (Kotlin: `resolvePaletteStyle` in `CommonTheme.kt`).
///
/// `chroma` is the HCT chroma of the seed color (from the parallel color-math
/// slice; Kotlin computes it via `Hct.fromInt(seedColor.toArgb())`) and is only
/// consulted for [`ThemePaletteStyle::Dynamic`] together with
/// `seed_from_artwork = true`; `None` is treated as `0.0`.
/// `is_fallback_seed` corresponds to the Kotlin check
/// `seedColor == ArtworkFallbackSeedColor` inside `dynamicArtworkPaletteStyle`
/// and is only consulted in the same branch (see
/// [`is_artwork_fallback_seed`]).
pub fn resolve_palette_style(
    style: ThemePaletteStyle,
    chroma: Option<f64>,
    seed_from_artwork: bool,
    is_fallback_seed: bool,
) -> PaletteStyle {
    match style {
        ThemePaletteStyle::TonalSpot => PaletteStyle::TonalSpot,
        ThemePaletteStyle::Vibrant => PaletteStyle::Vibrant,
        ThemePaletteStyle::Expressive => PaletteStyle::Expressive,
        ThemePaletteStyle::Rainbow => PaletteStyle::Rainbow,
        ThemePaletteStyle::FruitSalad => PaletteStyle::FruitSalad,
        ThemePaletteStyle::Monochrome => PaletteStyle::Monochrome,
        ThemePaletteStyle::Neutral => PaletteStyle::Neutral,
        ThemePaletteStyle::Content => PaletteStyle::Content,
        ThemePaletteStyle::Dynamic => {
            if seed_from_artwork {
                dynamic_artwork_palette_style(chroma.unwrap_or(0.0), is_fallback_seed)
            } else {
                PaletteStyle::TonalSpot
            }
        }
    }
}

/// Chooses the palette style for an artwork-derived seed (Kotlin:
/// `dynamicArtworkPaletteStyle` in `CommonTheme.kt`).
///
/// The fallback seed color maps to [`PaletteStyle::Monochrome`] regardless of
/// chroma; otherwise chroma `< 24.0` maps to [`PaletteStyle::Neutral`],
/// `< 48.0` to [`PaletteStyle::TonalSpot`] and the rest to
/// [`PaletteStyle::Vibrant`]. The chroma itself (Kotlin: `Hct.fromInt`) is
/// computed by the parallel color-math slice and passed in here.
pub fn dynamic_artwork_palette_style(chroma: f64, is_fallback_seed: bool) -> PaletteStyle {
    if is_fallback_seed {
        return PaletteStyle::Monochrome;
    }
    if chroma < 24.0 {
        PaletteStyle::Neutral
    } else if chroma < 48.0 {
        PaletteStyle::TonalSpot
    } else {
        PaletteStyle::Vibrant
    }
}

/// `true` when `color` equals [`ARTWORK_FALLBACK_SEED_COLOR`] (the Kotlin
/// check `seedColor == ArtworkFallbackSeedColor` in
/// `dynamicArtworkPaletteStyle`; Compose color equality includes alpha).
pub fn is_artwork_fallback_seed(color: Color) -> bool {
    color == ARTWORK_FALLBACK_SEED_COLOR
}

/// Validates a seed color like `themeColorScheme` in `CommonTheme.kt`:
/// an opaque, finite color is kept as-is; otherwise the alpha=1 retry
/// (`seedColor.copy(alpha = 1f)`) is used when it is opaque and finite;
/// otherwise [`DEFAULT_THEME_COLOR`] is returned.
///
/// With 8-bit ARGB storage every color has finite channels, so the retry
/// always succeeds and the default fallback is defensive only (see module
/// docs).
pub fn validate_seed(color: Color) -> Color {
    if color.is_opaque_and_finite() {
        return color;
    }
    let opaque = color.with_alpha(1.0);
    if opaque.is_opaque_and_finite() {
        opaque
    } else {
        DEFAULT_THEME_COLOR
    }
}

/// Sanitizes a contrast level like `themeColorScheme` in `CommonTheme.kt`:
/// finite values are coerced into `0.0..=1.0`, non-finite values (NaN,
/// ±infinity) become `0.0`.
pub fn sanitize_contrast(level: f64) -> f64 {
    if level.is_finite() {
        level.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The names of the ten roles that [`ColorSchemeRoles::pure_black`] sets to
/// black (Kotlin: the arguments of `ColorScheme.copy(...)` in
/// `ColorScheme.pureBlack()`), in the original order.
pub const PURE_BLACK_ROLES: [&str; 10] = [
    "surface",
    "background",
    "surface_dim",
    "surface_bright",
    "surface_container_lowest",
    "surface_container_low",
    "surface_container",
    "surface_container_high",
    "surface_container_highest",
    "surface_variant",
];

/// The color roles touched by pure black and/or the legibility check: the
/// union of the ten `pureBlack()` roles and the twelve `isLegible()` roles
/// from the Kotlin original (19 distinct roles).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorSchemeRoles {
    /// `primary` (legibility role).
    pub primary: Color,
    /// `onPrimary` (legibility role).
    pub on_primary: Color,
    /// `primaryContainer` (legibility role).
    pub primary_container: Color,
    /// `onPrimaryContainer` (legibility role).
    pub on_primary_container: Color,
    /// `secondaryContainer` (legibility role).
    pub secondary_container: Color,
    /// `onSecondaryContainer` (legibility role).
    pub on_secondary_container: Color,
    /// `background` (pure-black and legibility role).
    pub background: Color,
    /// `onBackground` (legibility role).
    pub on_background: Color,
    /// `surface` (pure-black and legibility role).
    pub surface: Color,
    /// `onSurface` (legibility role).
    pub on_surface: Color,
    /// `onSurfaceVariant` (legibility role).
    pub on_surface_variant: Color,
    /// `surfaceVariant` (pure-black role).
    pub surface_variant: Color,
    /// `surfaceDim` (pure-black role).
    pub surface_dim: Color,
    /// `surfaceBright` (pure-black role).
    pub surface_bright: Color,
    /// `surfaceContainerLowest` (pure-black role).
    pub surface_container_lowest: Color,
    /// `surfaceContainerLow` (pure-black role).
    pub surface_container_low: Color,
    /// `surfaceContainer` (pure-black role).
    pub surface_container: Color,
    /// `surfaceContainerHigh` (pure-black role).
    pub surface_container_high: Color,
    /// `surfaceContainerHighest` (pure-black and legibility role).
    pub surface_container_highest: Color,
}

impl ColorSchemeRoles {
    /// Sets exactly the ten [`PURE_BLACK_ROLES`] to opaque black and leaves
    /// every other role untouched (Kotlin: `ColorScheme.pureBlack()` in
    /// `CommonTheme.kt`). In the original this is applied only when
    /// `darkTheme && pureBlack`; that condition is caller logic.
    pub fn pure_black(&mut self) {
        self.surface = Color::BLACK;
        self.background = Color::BLACK;
        self.surface_dim = Color::BLACK;
        self.surface_bright = Color::BLACK;
        self.surface_container_lowest = Color::BLACK;
        self.surface_container_low = Color::BLACK;
        self.surface_container = Color::BLACK;
        self.surface_container_high = Color::BLACK;
        self.surface_container_highest = Color::BLACK;
        self.surface_variant = Color::BLACK;
    }

    /// Legibility check of `ColorSchemeLegibility.kt` (`ColorScheme.isLegible`):
    /// all twelve checked roles must be opaque and finite, the luminance
    /// ordering `surface < onSurface` must match `is_dark`, six text pairs must
    /// reach [`MIN_TEXT_CONTRAST`] and two control pairs must reach
    /// [`MIN_CONTROL_CONTRAST`].
    pub fn is_legible(&self, is_dark: bool) -> bool {
        let roles = [
            self.primary,
            self.on_primary,
            self.primary_container,
            self.on_primary_container,
            self.secondary_container,
            self.on_secondary_container,
            self.background,
            self.on_background,
            self.surface,
            self.on_surface,
            self.on_surface_variant,
            self.surface_container_highest,
        ];
        if roles.iter().any(|c| !c.is_opaque_and_finite()) {
            return false;
        }
        (self.surface.luminance() < self.on_surface.luminance()) == is_dark
            && contrast_ratio(self.on_surface, self.surface) >= MIN_TEXT_CONTRAST
            && contrast_ratio(self.on_background, self.background) >= MIN_TEXT_CONTRAST
            && contrast_ratio(self.on_surface, self.surface_container_highest) >= MIN_TEXT_CONTRAST
            && contrast_ratio(self.on_primary, self.primary) >= MIN_TEXT_CONTRAST
            && contrast_ratio(self.on_primary_container, self.primary_container)
                >= MIN_TEXT_CONTRAST
            && contrast_ratio(self.on_secondary_container, self.secondary_container)
                >= MIN_TEXT_CONTRAST
            && contrast_ratio(self.on_surface_variant, self.surface) >= MIN_CONTROL_CONTRAST
            && contrast_ratio(self.primary, self.surface) >= MIN_CONTROL_CONTRAST
    }

    /// Returns `self` when legible, otherwise the result of `fallback`
    /// (Kotlin: `ColorScheme.orIfIllegible` in `ColorSchemeLegibility.kt`).
    pub fn or_if_illegible(self, is_dark: bool, fallback: impl FnOnce() -> Self) -> Self {
        if self.is_legible(is_dark) {
            self
        } else {
            fallback()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Color = Color::BLACK;
    const WHITE: Color = Color::WHITE;
    // 8-bit grays used as boundary vectors around the contrast thresholds.
    const GRAY_77: Color = Color::from_argb(0xFF4D4D4D);
    const GRAY_78: Color = Color::from_argb(0xFF4E4E4E);
    const GRAY_108: Color = Color::from_argb(0xFF6C6C6C);
    const GRAY_109: Color = Color::from_argb(0xFF6D6D6D);

    /// A legible dark scheme: every checked contrast is 21.0 (black/white).
    fn legible_dark_scheme() -> ColorSchemeRoles {
        ColorSchemeRoles {
            primary: WHITE,
            on_primary: BLACK,
            primary_container: WHITE,
            on_primary_container: BLACK,
            secondary_container: WHITE,
            on_secondary_container: BLACK,
            background: BLACK,
            on_background: WHITE,
            surface: BLACK,
            on_surface: WHITE,
            on_surface_variant: WHITE,
            surface_variant: BLACK,
            surface_dim: BLACK,
            surface_bright: BLACK,
            surface_container_lowest: BLACK,
            surface_container_low: BLACK,
            surface_container: BLACK,
            surface_container_high: BLACK,
            surface_container_highest: BLACK,
        }
    }

    /// A legible light scheme: every checked contrast is 21.0 (white/black).
    fn legible_light_scheme() -> ColorSchemeRoles {
        ColorSchemeRoles {
            primary: BLACK,
            on_primary: WHITE,
            primary_container: BLACK,
            on_primary_container: WHITE,
            secondary_container: BLACK,
            on_secondary_container: WHITE,
            background: WHITE,
            on_background: BLACK,
            surface: WHITE,
            on_surface: BLACK,
            on_surface_variant: BLACK,
            surface_variant: WHITE,
            surface_dim: WHITE,
            surface_bright: WHITE,
            surface_container_lowest: WHITE,
            surface_container_low: WHITE,
            surface_container: WHITE,
            surface_container_high: WHITE,
            surface_container_highest: WHITE,
        }
    }

    fn assert_close(actual: f64, expected: f64, eps: f64, what: &str) {
        assert!(
            (actual - expected).abs() <= eps,
            "{what}: expected {expected}, got {actual}"
        );
    }

    #[test]
    fn spacing_golden_values() {
        // MdSpacing.kt: xxs 4, xs 8, sm 16, md 24, lg 32, xl 48 dp.
        assert_eq!(spacing::XXS, 4.0);
        assert_eq!(spacing::XS, 8.0);
        assert_eq!(spacing::SM, 16.0);
        assert_eq!(spacing::MD, 24.0);
        assert_eq!(spacing::LG, 32.0);
        assert_eq!(spacing::XL, 48.0);
    }

    #[test]
    fn shape_radii_golden_values() {
        // Shapes.kt: MetrolistShapes 16/20/24/28/32, ComponentShapes
        // 20/32(top)/8/12/32/28/20/8/24/6, gridCellShape 12, gridCellInset 4 dp.
        let r = METROLIST_SHAPE_RADII;
        assert_eq!(r.extra_small, 16.0);
        assert_eq!(r.small, 20.0);
        assert_eq!(r.medium, 24.0);
        assert_eq!(r.large, 28.0);
        assert_eq!(r.extra_large, 32.0);
        assert_eq!(r.card, 20.0);
        assert_eq!(r.bottom_sheet_top, 32.0);
        assert_eq!(r.small_thumbnail, 8.0);
        assert_eq!(r.thumbnail, 12.0);
        assert_eq!(r.album_art, 32.0);
        assert_eq!(r.menu_exterior, 28.0);
        assert_eq!(r.menu_group, 20.0);
        assert_eq!(r.menu_item, 8.0);
        assert_eq!(r.search_exterior, 24.0);
        assert_eq!(r.search_item, 6.0);
        assert_eq!(r.grid_cell, 12.0);
        assert_eq!(GRID_CELL_INSET, 4.0);
    }

    #[test]
    fn typography_golden_values() {
        // Typography.kt, verified value by value against the Kotlin source.
        let t = METROLIST_TYPOGRAPHY;
        let cases: [(&str, TextStyle, f32, f32, f32, FontWeight); 15] = [
            (
                "displayLarge",
                t.display_large,
                57.0,
                64.0,
                -0.25,
                FontWeight::Bold,
            ),
            (
                "displayMedium",
                t.display_medium,
                45.0,
                52.0,
                0.0,
                FontWeight::Bold,
            ),
            (
                "displaySmall",
                t.display_small,
                36.0,
                44.0,
                0.0,
                FontWeight::Bold,
            ),
            (
                "headlineLarge",
                t.headline_large,
                32.0,
                40.0,
                0.0,
                FontWeight::Bold,
            ),
            (
                "headlineMedium",
                t.headline_medium,
                28.0,
                36.0,
                0.0,
                FontWeight::Bold,
            ),
            (
                "headlineSmall",
                t.headline_small,
                24.0,
                32.0,
                0.0,
                FontWeight::Bold,
            ),
            (
                "titleLarge",
                t.title_large,
                22.0,
                28.0,
                0.0,
                FontWeight::SemiBold,
            ),
            (
                "titleMedium",
                t.title_medium,
                16.0,
                24.0,
                0.15,
                FontWeight::SemiBold,
            ),
            (
                "titleSmall",
                t.title_small,
                14.0,
                20.0,
                0.1,
                FontWeight::SemiBold,
            ),
            (
                "bodyLarge",
                t.body_large,
                16.0,
                24.0,
                0.5,
                FontWeight::Normal,
            ),
            (
                "bodyMedium",
                t.body_medium,
                14.0,
                20.0,
                0.25,
                FontWeight::Normal,
            ),
            (
                "bodySmall",
                t.body_small,
                12.0,
                16.0,
                0.4,
                FontWeight::Normal,
            ),
            (
                "labelLarge",
                t.label_large,
                14.0,
                20.0,
                0.1,
                FontWeight::Medium,
            ),
            (
                "labelMedium",
                t.label_medium,
                12.0,
                16.0,
                0.5,
                FontWeight::Medium,
            ),
            (
                "labelSmall",
                t.label_small,
                11.0,
                16.0,
                0.5,
                FontWeight::Medium,
            ),
        ];
        for (name, style, font_size, line_height, letter_spacing, weight) in cases {
            assert_eq!(style.font_size, font_size, "{name} fontSize");
            assert_eq!(style.line_height, line_height, "{name} lineHeight");
            assert_eq!(style.letter_spacing, letter_spacing, "{name} letterSpacing");
            assert_eq!(style.weight, weight, "{name} fontWeight");
        }
    }

    #[test]
    fn font_weight_values() {
        // Compose FontWeight defaults.
        assert_eq!(FontWeight::Normal.value(), 400);
        assert_eq!(FontWeight::Medium.value(), 500);
        assert_eq!(FontWeight::SemiBold.value(), 600);
        assert_eq!(FontWeight::Bold.value(), 700);
    }

    #[test]
    fn color_argb_roundtrip_and_channels() {
        let c = Color::from_argb(0xFF6750A4);
        assert_eq!(c.to_argb(), 0xFF6750A4);
        assert_eq!(Color::from_argb(c.to_argb()), c);
        // Channel goldens computed independently (python3, f32 byte/255.0).
        assert_close(c.alpha() as f64, 1.0, 1e-6, "alpha");
        assert_close(c.red() as f64, 0.40392157435417175, 1e-6, "red");
        assert_close(c.green() as f64, 0.3137255012989044, 1e-6, "green");
        assert_close(c.blue() as f64, 0.6431372761726379, 1e-6, "blue");

        let f = ARTWORK_FALLBACK_SEED_COLOR;
        assert_close(f.red() as f64, 0.25882354378700256, 1e-6, "fallback red");
        assert_close(f.green() as f64, 0.5215686559677124, 1e-6, "fallback green");
        assert_close(f.blue() as f64, 0.95686274766922, 1e-6, "fallback blue");

        assert_eq!(Color::from_argb(0x00000000).alpha(), 0.0);
        assert_eq!(BLACK.alpha(), 1.0);
        assert_eq!(BLACK.red(), 0.0);
        assert_eq!(WHITE.blue(), 1.0);
    }

    #[test]
    fn color_with_alpha() {
        let c = Color::from_argb(0x80123456);
        assert_eq!(c.with_alpha(1.0).to_argb(), 0xFF123456);
        assert_eq!(c.with_alpha(0.0).to_argb(), 0x00123456);
        assert_eq!(c.with_alpha(0.5).to_argb(), 0x80123456);
        // Out-of-range and non-finite input saturates instead of panicking.
        assert_eq!(c.with_alpha(2.0).to_argb(), 0xFF123456);
        assert_eq!(c.with_alpha(f32::NAN).to_argb(), 0x00123456);
    }

    #[test]
    fn luminance_golden_values() {
        // Goldens computed independently with python3, replicating the androidx
        // algorithm (f32 channels, f64 EOTF with a=1/1.055, b=0.055/1.055,
        // c=1/12.92, d=0.04045, gamma=2.4, f64 weighted sum, rounded to f32).
        let cases: [(u32, f64); 14] = [
            (0xFF000000, 0.0),
            (0xFFFFFFFF, 1.0),
            (0xFF808080, 0.2158605307340622),
            (0xFFFF0000, 0.2125999927520752),
            (0xFF00FF00, 0.7152000069618225),
            (0xFF0000FF, 0.0722000002861023),
            (0xFF6750A4, 0.11301223188638687),
            (0xFF4285F4, 0.24464964866638184),
            (0xFF4D4D4D, 0.07421357184648514),
            (0xFF4E4E4E, 0.07618539035320282),
            (0xFF6C6C6C, 0.14995978772640228),
            (0xFF6D6D6D, 0.15292616188526154),
            (0xFF404040, 0.05126946419477463),
            (0xFFC0C0C0, 0.5271151661872864),
        ];
        for (argb, expected) in cases {
            let actual = Color::from_argb(argb).luminance() as f64;
            assert_close(actual, expected, 1e-6, &format!("luminance(0x{argb:08X})"));
        }
        assert_eq!(BLACK.luminance(), 0.0);
        assert_eq!(WHITE.luminance(), 1.0);
    }

    #[test]
    fn contrast_ratio_golden_values() {
        // Goldens computed independently with python3 (see luminance test).
        let cases: [(Color, Color, f64); 12] = [
            (GRAY_108, BLACK, 3.999195754528045),
            (GRAY_109, BLACK, 4.05852323770523),
            (GRAY_77, BLACK, 2.4842714369297028),
            (GRAY_78, BLACK, 2.523707807064056),
            (Color::from_argb(0xFFFF0000), WHITE, 3.99847688111447),
            (Color::from_argb(0xFF808080), BLACK, 5.317210614681243),
            (DEFAULT_THEME_COLOR, WHITE, 6.441234426701236),
            (DEFAULT_THEME_COLOR, BLACK, 3.260244637727737),
            (ARTWORK_FALLBACK_SEED_COLOR, WHITE, 3.5635542236429627),
            (Color::from_argb(0xFF404040), WHITE, 10.368377164319773),
            (Color::from_argb(0xFFC0C0C0), BLACK, 11.542303323745728),
            (GRAY_108, GRAY_109, 1.014834853510237),
        ];
        for (a, b, expected) in cases {
            let actual = contrast_ratio(a, b);
            assert_close(
                actual,
                expected,
                1e-9,
                &format!("contrast(0x{:08X}, 0x{:08X})", a.to_argb(), b.to_argb()),
            );
        }
        // Exact values: black/white is exactly 21.0 in f64, identical colors
        // exactly 1.0, and the ratio is symmetric bit-for-bit.
        assert_eq!(contrast_ratio(BLACK, WHITE), 21.0);
        assert_eq!(contrast_ratio(WHITE, BLACK), 21.0);
        assert_eq!(contrast_ratio(BLACK, BLACK), 1.0);
        assert_eq!(
            contrast_ratio(GRAY_77, GRAY_108),
            contrast_ratio(GRAY_108, GRAY_77)
        );
    }

    #[test]
    fn is_opaque_and_finite_cases() {
        assert!(BLACK.is_opaque_and_finite());
        assert!(DEFAULT_THEME_COLOR.is_opaque_and_finite());
        assert!(!Color::from_argb(0x80000000).is_opaque_and_finite());
        assert!(!Color::from_argb(0x00FFFFFF).is_opaque_and_finite());
        assert!(!Color::from_argb(0x7FFFFFFF).is_opaque_and_finite());
    }

    #[test]
    fn is_legible_accepts_valid_schemes() {
        assert!(legible_dark_scheme().is_legible(true));
        assert!(legible_light_scheme().is_legible(false));
    }

    #[test]
    fn is_legible_rejects_wrong_luminance_ordering() {
        // Dark scheme whose surface is lighter than onSurface: the ordering
        // check fails even though every contrast ratio is 21.0.
        let mut dark = legible_light_scheme();
        assert!(!dark.is_legible(true));
        dark = legible_dark_scheme();
        assert!(!dark.is_legible(false));
    }

    #[test]
    fn is_legible_rejects_non_opaque_roles() {
        // Each representative legibility role with alpha < 1 makes the scheme
        // illegible.
        let mut s = legible_dark_scheme();
        s.on_surface = Color::from_argb(0x80FFFFFF);
        assert!(!s.is_legible(true));

        let mut s = legible_dark_scheme();
        s.primary = Color::from_argb(0x00FFFFFF);
        assert!(!s.is_legible(true));

        let mut s = legible_dark_scheme();
        s.surface_container_highest = Color::from_argb(0x7F000000);
        assert!(!s.is_legible(true));

        let mut s = legible_dark_scheme();
        s.on_background = Color::from_argb(0x80FFFFFF);
        assert!(!s.is_legible(true));

        // Roles outside the twelve checked ones do not affect legibility.
        let mut s = legible_dark_scheme();
        s.surface_dim = Color::from_argb(0x80000000);
        s.surface_variant = Color::from_argb(0x00FFFFFF);
        assert!(s.is_legible(true));
    }

    #[test]
    fn is_legible_text_contrast_threshold() {
        // Exact ratios of 4.0 are not constructible from 8-bit sRGB colors
        // (f32 luminance granularity ~1.5e-8 vs the ~4e-16-wide f64 rounding
        // window of the division; true for the Kotlin original too), so the
        // threshold is pinned from both sides with the nearest constructible
        // ratios: gray108/black = 3.9992 (< 4.0) and gray109/black = 4.0585
        // (>= 4.0), goldens computed independently with python3.
        let mut s = legible_dark_scheme();
        s.on_surface = GRAY_108;
        assert!(!s.is_legible(true));

        let mut s = legible_dark_scheme();
        s.on_surface = GRAY_109;
        assert!(s.is_legible(true));
    }

    #[test]
    fn is_legible_control_contrast_threshold() {
        // Same boundary strategy for MIN_CONTROL_CONTRAST = 2.5:
        // gray77/black = 2.4843 (< 2.5), gray78/black = 2.5237 (>= 2.5).
        let mut s = legible_dark_scheme();
        s.on_surface_variant = GRAY_77;
        assert!(!s.is_legible(true));

        let mut s = legible_dark_scheme();
        s.on_surface_variant = GRAY_78;
        assert!(s.is_legible(true));

        // primary vs surface is the second control pair.
        let mut s = legible_dark_scheme();
        s.primary = GRAY_77;
        s.on_primary = WHITE;
        assert!(!s.is_legible(true));

        let mut s = legible_dark_scheme();
        s.primary = GRAY_78;
        s.on_primary = WHITE;
        assert!(s.is_legible(true));
    }

    #[test]
    fn pure_black_sets_exactly_ten_roles() {
        let mut s = ColorSchemeRoles {
            primary: Color::from_argb(0xFF111111),
            on_primary: Color::from_argb(0xFF222222),
            primary_container: Color::from_argb(0xFF333333),
            on_primary_container: Color::from_argb(0xFF444444),
            secondary_container: Color::from_argb(0xFF555555),
            on_secondary_container: Color::from_argb(0xFF666666),
            background: Color::from_argb(0xFF777777),
            on_background: Color::from_argb(0xFF888888),
            surface: Color::from_argb(0xFF999999),
            on_surface: Color::from_argb(0xFFAAAAAA),
            on_surface_variant: Color::from_argb(0xFFBBBBBB),
            surface_variant: Color::from_argb(0xFFCCCCCC),
            surface_dim: Color::from_argb(0xFFDDDDDD),
            surface_bright: Color::from_argb(0xFFEEEEEE),
            surface_container_lowest: Color::from_argb(0xFF101010),
            surface_container_low: Color::from_argb(0xFF202020),
            surface_container: Color::from_argb(0xFF303030),
            surface_container_high: Color::from_argb(0xFF404040),
            surface_container_highest: Color::from_argb(0xFF505050),
        };
        let before = s;
        s.pure_black();

        // The ten pure-black roles (CommonTheme.kt pureBlack() copy arguments).
        assert_eq!(s.surface, BLACK);
        assert_eq!(s.background, BLACK);
        assert_eq!(s.surface_dim, BLACK);
        assert_eq!(s.surface_bright, BLACK);
        assert_eq!(s.surface_container_lowest, BLACK);
        assert_eq!(s.surface_container_low, BLACK);
        assert_eq!(s.surface_container, BLACK);
        assert_eq!(s.surface_container_high, BLACK);
        assert_eq!(s.surface_container_highest, BLACK);
        assert_eq!(s.surface_variant, BLACK);

        // All other roles are untouched.
        assert_eq!(s.primary, before.primary);
        assert_eq!(s.on_primary, before.on_primary);
        assert_eq!(s.primary_container, before.primary_container);
        assert_eq!(s.on_primary_container, before.on_primary_container);
        assert_eq!(s.secondary_container, before.secondary_container);
        assert_eq!(s.on_secondary_container, before.on_secondary_container);
        assert_eq!(s.on_background, before.on_background);
        assert_eq!(s.on_surface, before.on_surface);
        assert_eq!(s.on_surface_variant, before.on_surface_variant);

        assert_eq!(
            PURE_BLACK_ROLES,
            [
                "surface",
                "background",
                "surface_dim",
                "surface_bright",
                "surface_container_lowest",
                "surface_container_low",
                "surface_container",
                "surface_container_high",
                "surface_container_highest",
                "surface_variant",
            ]
        );
    }

    #[test]
    fn or_if_illegible_selects_fallback() {
        let legible = legible_dark_scheme();
        let result = legible.or_if_illegible(true, legible_light_scheme);
        assert_eq!(result, legible);

        let mut illegible = legible_dark_scheme();
        illegible.on_surface = GRAY_108;
        let fallback = legible_light_scheme();
        let result = illegible.or_if_illegible(true, || fallback);
        assert_eq!(result, fallback);
    }

    #[test]
    fn resolve_palette_style_direct_mappings() {
        // CommonTheme.kt resolvePaletteStyle: the eight fixed mappings.
        assert_eq!(
            resolve_palette_style(ThemePaletteStyle::TonalSpot, None, false, false),
            PaletteStyle::TonalSpot
        );
        assert_eq!(
            resolve_palette_style(ThemePaletteStyle::Vibrant, None, false, false),
            PaletteStyle::Vibrant
        );
        assert_eq!(
            resolve_palette_style(ThemePaletteStyle::Expressive, None, false, false),
            PaletteStyle::Expressive
        );
        assert_eq!(
            resolve_palette_style(ThemePaletteStyle::Rainbow, None, false, false),
            PaletteStyle::Rainbow
        );
        assert_eq!(
            resolve_palette_style(ThemePaletteStyle::FruitSalad, None, false, false),
            PaletteStyle::FruitSalad
        );
        assert_eq!(
            resolve_palette_style(ThemePaletteStyle::Monochrome, None, false, false),
            PaletteStyle::Monochrome
        );
        assert_eq!(
            resolve_palette_style(ThemePaletteStyle::Neutral, None, false, false),
            PaletteStyle::Neutral
        );
        assert_eq!(
            resolve_palette_style(ThemePaletteStyle::Content, None, false, false),
            PaletteStyle::Content
        );
    }

    #[test]
    fn resolve_palette_style_dynamic_without_artwork() {
        // DYNAMIC without an artwork seed is always TonalSpot, regardless of
        // chroma and the fallback flag.
        assert_eq!(
            resolve_palette_style(ThemePaletteStyle::Dynamic, None, false, false),
            PaletteStyle::TonalSpot
        );
        assert_eq!(
            resolve_palette_style(ThemePaletteStyle::Dynamic, Some(100.0), false, true),
            PaletteStyle::TonalSpot
        );
    }

    #[test]
    fn resolve_palette_style_dynamic_artwork_chroma_thresholds() {
        // dynamicArtworkPaletteStyle chroma thresholds 24.0/48.0, boundary
        // values taken from the Kotlin when branches (chroma < 24.0, < 48.0).
        let cases: [(Option<f64>, PaletteStyle); 7] = [
            (Some(0.0), PaletteStyle::Neutral),
            (Some(23.9), PaletteStyle::Neutral),
            (Some(24.0), PaletteStyle::TonalSpot),
            (Some(47.9), PaletteStyle::TonalSpot),
            (Some(48.0), PaletteStyle::Vibrant),
            (Some(100.0), PaletteStyle::Vibrant),
            // None is treated as 0.0 (documented deviation).
            (None, PaletteStyle::Neutral),
        ];
        for (chroma, expected) in cases {
            assert_eq!(
                resolve_palette_style(ThemePaletteStyle::Dynamic, chroma, true, false),
                expected,
                "chroma {chroma:?}"
            );
        }
    }

    #[test]
    fn resolve_palette_style_dynamic_artwork_fallback_seed() {
        // The fallback seed color wins over any chroma (Kotlin checks
        // seedColor == ArtworkFallbackSeedColor first).
        for chroma in [
            None,
            Some(0.0),
            Some(23.9),
            Some(24.0),
            Some(48.0),
            Some(100.0),
        ] {
            assert_eq!(
                resolve_palette_style(ThemePaletteStyle::Dynamic, chroma, true, true),
                PaletteStyle::Monochrome,
                "chroma {chroma:?}"
            );
        }
    }

    #[test]
    fn resolve_palette_style_ignores_artwork_flags_for_fixed_styles() {
        // The artwork parameters are only consulted for DYNAMIC.
        assert_eq!(
            resolve_palette_style(ThemePaletteStyle::Vibrant, Some(50.0), true, true),
            PaletteStyle::Vibrant
        );
        assert_eq!(
            resolve_palette_style(ThemePaletteStyle::Neutral, None, true, true),
            PaletteStyle::Neutral
        );
        assert_eq!(
            resolve_palette_style(ThemePaletteStyle::Monochrome, Some(0.0), true, false),
            PaletteStyle::Monochrome
        );
    }

    #[test]
    fn dynamic_artwork_palette_style_boundaries() {
        assert_eq!(
            dynamic_artwork_palette_style(23.9, false),
            PaletteStyle::Neutral
        );
        assert_eq!(
            dynamic_artwork_palette_style(24.0, false),
            PaletteStyle::TonalSpot
        );
        assert_eq!(
            dynamic_artwork_palette_style(47.9, false),
            PaletteStyle::TonalSpot
        );
        assert_eq!(
            dynamic_artwork_palette_style(48.0, false),
            PaletteStyle::Vibrant
        );
        assert_eq!(
            dynamic_artwork_palette_style(100.0, true),
            PaletteStyle::Monochrome
        );
        assert_eq!(
            dynamic_artwork_palette_style(0.0, true),
            PaletteStyle::Monochrome
        );
    }

    #[test]
    fn is_artwork_fallback_seed_comparison() {
        assert!(is_artwork_fallback_seed(ARTWORK_FALLBACK_SEED_COLOR));
        assert!(is_artwork_fallback_seed(Color::from_argb(0xFF4285F4)));
        assert!(!is_artwork_fallback_seed(DEFAULT_THEME_COLOR));
        // Compose color equality includes alpha.
        assert!(!is_artwork_fallback_seed(Color::from_argb(0x804285F4)));
    }

    #[test]
    fn validate_seed_cases() {
        // Opaque and finite: kept as-is.
        assert_eq!(validate_seed(DEFAULT_THEME_COLOR), DEFAULT_THEME_COLOR);
        assert_eq!(validate_seed(BLACK), BLACK);
        // Alpha < 1 with finite channels: the alpha=1 retry applies
        // (themeColorScheme: seedColor.copy(alpha = 1f)).
        assert_eq!(
            validate_seed(Color::from_argb(0x806750A4)),
            Color::from_argb(0xFF6750A4)
        );
        assert_eq!(
            validate_seed(Color::from_argb(0x00000000)),
            Color::from_argb(0xFF000000)
        );
        // The non-finite -> DefaultThemeColor branch of the original is not
        // constructible with 8-bit ARGB storage (see module docs): every Color
        // has finite channels, so the alpha=1 retry always succeeds.
    }

    #[test]
    fn sanitize_contrast_cases() {
        assert_eq!(sanitize_contrast(0.0), 0.0);
        assert_eq!(sanitize_contrast(0.5), 0.5);
        assert_eq!(sanitize_contrast(1.0), 1.0);
        assert_eq!(sanitize_contrast(-0.5), 0.0);
        assert_eq!(sanitize_contrast(1.5), 1.0);
        assert_eq!(sanitize_contrast(f64::NAN), 0.0);
        assert_eq!(sanitize_contrast(f64::INFINITY), 0.0);
        assert_eq!(sanitize_contrast(f64::NEG_INFINITY), 0.0);
    }

    #[test]
    fn default_colors_match_kotlin() {
        // CommonTheme.kt: DefaultThemeColor 0xFF6750A4, ArtworkFallbackSeedColor
        // 0xFF4285F4.
        assert_eq!(DEFAULT_THEME_COLOR.to_argb(), 0xFF6750A4);
        assert_eq!(ARTWORK_FALLBACK_SEED_COLOR.to_argb(), 0xFF4285F4);
        assert_eq!(MIN_TEXT_CONTRAST, 4.0);
        assert_eq!(MIN_CONTROL_CONTRAST, 2.5);
    }
}
