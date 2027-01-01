//! End-to-end Dynamic Color wiring, ported from Metrolist's
//! `CommonTheme.kt` (`themeColorScheme`, `selectArtworkSeedColor`) on top of
//! the ported building blocks in [`super::color`], [`super::data`],
//! [`super::palette`] and [`super::scheme`].
//!
//! Sources:
//!
//! - `shared/src/commonMain/kotlin/com/metrolist/shared/ui/theme/CommonTheme.kt`:
//!   `themeColorScheme` (seed validation, contrast sanitizing, style
//!   resolution, legibility fallback to the default seed) and
//!   `selectArtworkSeedColor` (bounded 128x128 sampling, alpha < 128 skip,
//!   first-seen-order counting, `Score.score(..., fallbackColorArgb =
//!   ArtworkFallbackSeedColor).first()`).
//! - MaterialKolor 6.1.0 `ktx/DynamicScheme.kt` `Color.toDynamicScheme`:
//!   the `PaletteStyle` -> scheme-variant constructor mapping used by
//!   Metrolist's `generatedColorScheme`.
//! - MaterialKolor `material3/DynamicColorScheme.kt` defaults:
//!   `Contrast.Default.value = 0.0`, `DynamicScheme.Platform.Default` =
//!   upstream `DynamicScheme.DEFAULT_PLATFORM = Platform.PHONE`
//!   (`dynamiccolor/DynamicScheme.java` of revision `bd811e4`).
//! - MaterialKolor `tools/mcu-source-transformer` `SemanticRules.kt`
//!   `scoreFallback`: upstream `Score.score` overloads collapse to one
//!   function with defaults `desired = 4`,
//!   `fallbackColorArgb = 0xff4285f4`, `filter = true`; Metrolist calls it
//!   with named `fallbackColorArgb` and takes `.first()`.
//!
//! # Documented deviations
//!
//! - `themeColorScheme` returns the ported [`DynamicScheme`] (59 roles via
//!   [`DynamicScheme::role_argb`]) instead of the Compose `ColorScheme`;
//!   [`scheme_roles`] extracts the 19-role [`ColorSchemeRoles`] view used by
//!   pure black and legibility.
//! - With `u32` ARGB colors every channel is finite, so the Kotlin
//!   `seed == null -> DefaultThemeColor` path is unreachable;
//!   [`super::data::validate_seed`] mirrors this (opaque kept, alpha < 1
//!   retried with alpha = 1). The `seed == DefaultThemeColor` short-circuit
//!   of the legibility fallback is preserved exactly.
//! - `selectArtworkSeedColor`'s custom open-addressing hash table is an
//!   implementation detail; this port keeps the observable behavior
//!   (first-seen order + counts) with a `HashMap` index plus a `Vec`.
//! - `rememberArtworkSeedColor` (Compose/Coil image loading) and
//!   `getGradientColors` (HSV helper) are not ported; they are UI-runtime
//!   concerns, not theme math.

use super::color::Hct;
use super::data::{
    is_artwork_fallback_seed, resolve_palette_style, sanitize_contrast, validate_seed, Color,
    ColorSchemeRoles, PaletteStyle, ThemePaletteStyle, ARTWORK_FALLBACK_SEED_COLOR,
    DEFAULT_THEME_COLOR,
};
use super::palette::Score;
use super::scheme::{DynamicScheme, Platform, Role, SpecVersion};

/// The spec version Metrolist requests (`CommonTheme.kt`
/// `generatedColorScheme` passes `specVersion = SPEC_2025` explicitly).
const SPEC_VERSION: SpecVersion = SpecVersion::Spec2025;

/// The platform default (`DynamicScheme.DEFAULT_PLATFORM = Platform.PHONE`
/// upstream; MaterialKolor's `dynamicColorScheme` does not override it).
const PLATFORM: Platform = Platform::Phone;

/// Port of MaterialKolor `Color.toDynamicScheme` (ktx/DynamicScheme.kt) as
/// used by Metrolist's `generatedColorScheme`: maps the resolved
/// [`PaletteStyle`] to the scheme-variant constructor with [`SPEC_VERSION`]
/// and the [`PLATFORM`] default.
pub fn generated_color_scheme(
    seed: Color,
    is_dark: bool,
    style: PaletteStyle,
    contrast_level: f64,
) -> DynamicScheme {
    let hct = Hct::from_int(seed.argb);
    let seeds = [hct];
    match style {
        PaletteStyle::TonalSpot => {
            DynamicScheme::tonal_spot(&seeds, is_dark, contrast_level, SPEC_VERSION, PLATFORM)
        }
        PaletteStyle::Neutral => {
            DynamicScheme::neutral(&seeds, is_dark, contrast_level, SPEC_VERSION, PLATFORM)
        }
        PaletteStyle::Vibrant => {
            DynamicScheme::vibrant(&seeds, is_dark, contrast_level, SPEC_VERSION, PLATFORM)
        }
        PaletteStyle::Expressive => {
            DynamicScheme::expressive(&seeds, is_dark, contrast_level, SPEC_VERSION, PLATFORM)
        }
        PaletteStyle::Rainbow => {
            DynamicScheme::rainbow(&seeds, is_dark, contrast_level, SPEC_VERSION, PLATFORM)
        }
        PaletteStyle::FruitSalad => {
            DynamicScheme::fruit_salad(&seeds, is_dark, contrast_level, SPEC_VERSION, PLATFORM)
        }
        PaletteStyle::Monochrome => {
            DynamicScheme::monochrome(&seeds, is_dark, contrast_level, SPEC_VERSION, PLATFORM)
        }
        PaletteStyle::Fidelity => {
            DynamicScheme::fidelity(&seeds, is_dark, contrast_level, SPEC_VERSION, PLATFORM)
        }
        PaletteStyle::Content => {
            DynamicScheme::content(&seeds, is_dark, contrast_level, SPEC_VERSION, PLATFORM)
        }
    }
}

/// Extracts the 19-role [`ColorSchemeRoles`] view (pure-black + legibility
/// roles) from a generated scheme.
pub fn scheme_roles(scheme: &DynamicScheme) -> ColorSchemeRoles {
    let c = |role: Role| Color::from_argb(scheme.role_argb(role));
    ColorSchemeRoles {
        primary: c(Role::Primary),
        on_primary: c(Role::OnPrimary),
        primary_container: c(Role::PrimaryContainer),
        on_primary_container: c(Role::OnPrimaryContainer),
        secondary_container: c(Role::SecondaryContainer),
        on_secondary_container: c(Role::OnSecondaryContainer),
        background: c(Role::Background),
        on_background: c(Role::OnBackground),
        surface: c(Role::Surface),
        on_surface: c(Role::OnSurface),
        on_surface_variant: c(Role::OnSurfaceVariant),
        surface_variant: c(Role::SurfaceVariant),
        surface_dim: c(Role::SurfaceDim),
        surface_bright: c(Role::SurfaceBright),
        surface_container_lowest: c(Role::SurfaceContainerLowest),
        surface_container_low: c(Role::SurfaceContainerLow),
        surface_container: c(Role::SurfaceContainer),
        surface_container_high: c(Role::SurfaceContainerHigh),
        surface_container_highest: c(Role::SurfaceContainerHighest),
    }
}

/// The legibility-fallback decision of `themeColorScheme`:
/// `seed == DefaultThemeColor || scheme.isLegible(isDark)` returns the
/// scheme as-is, otherwise it is regenerated with the default seed.
/// Extracted as a pure function so the branch is testable without needing a
/// naturally illegible generated scheme.
fn needs_default_seed_fallback(seed: Color, roles: &ColorSchemeRoles, is_dark: bool) -> bool {
    seed.argb != DEFAULT_THEME_COLOR.argb && !roles.is_legible(is_dark)
}

/// Port of `CommonTheme.kt` `themeColorScheme` (without the Composable
/// `rememberDynamicColorScheme` wrapper): validates the seed, sanitizes the
/// contrast level, resolves the palette style (computing the seed chroma via
/// [`Hct::from_int`] for the dynamic-artwork branch, like Kotlin's
/// `Hct.fromInt(seedColor.toArgb()).chroma`), generates the scheme and falls
/// back to the default seed when the result is illegible.
pub fn theme_color_scheme(
    seed_color: Color,
    is_dark: bool,
    palette_style: ThemePaletteStyle,
    contrast_level: f64,
    seed_from_artwork: bool,
) -> DynamicScheme {
    let seed = validate_seed(seed_color);
    let contrast = sanitize_contrast(contrast_level);
    // Kotlin: resolvePaletteStyle(paletteStyle, seed ?: DefaultThemeColor,
    // seedFromArtwork); the seed color is only consulted for DYNAMIC +
    // artwork, where dynamicArtworkPaletteStyle computes the chroma itself.
    let chroma = if seed_from_artwork && palette_style == ThemePaletteStyle::Dynamic {
        Some(Hct::from_int(seed.argb).chroma())
    } else {
        None
    };
    let style = resolve_palette_style(
        palette_style,
        chroma,
        seed_from_artwork,
        is_artwork_fallback_seed(seed),
    );
    let scheme = generated_color_scheme(seed, is_dark, style, contrast);
    if needs_default_seed_fallback(seed, &scheme_roles(&scheme), is_dark) {
        // Kotlin logs a warning here ("Generated ... palette is illegible;
        // using the default seed") and regenerates with DefaultThemeColor.
        generated_color_scheme(
            Color::from_argb(DEFAULT_THEME_COLOR.argb),
            is_dark,
            style,
            contrast,
        )
    } else {
        scheme
    }
}

/// Port of `CommonTheme.kt` `selectArtworkSeedColor`: samples the artwork on
/// a bounded grid of at most 128x128 pixels, skips pixels with alpha < 128,
/// forces the kept pixels opaque, counts colors in first-seen order and
/// returns the best-scored color
/// (`Score.score(colors, fallbackColorArgb = ArtworkFallbackSeedColor)
/// .first()`, i.e. desired = 4 and filter = true per the MaterialKolor
/// transformer defaults).
///
/// `pixel_at(x, y)` returns the pixel as ARGB (`0xAARRGGBB`), like the
/// Kotlin `pixelAt` returning an `Int`.
pub fn select_artwork_seed_color(
    width: i32,
    height: i32,
    pixel_at: impl Fn(i32, i32) -> u32,
) -> Color {
    if width <= 0 || height <= 0 {
        return Color::from_argb(DEFAULT_THEME_COLOR.argb);
    }
    let sample_width = width.min(128);
    let sample_height = height.min(128);
    let sample_count = sample_width * sample_height;
    // First-seen-order counting (Kotlin uses a custom open-addressing table
    // feeding a LinkedHashMap; the observable result is the same order).
    let mut counts: Vec<(u32, u32)> = Vec::new();
    let mut index_of: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    for index in 0..sample_count {
        // Kotlin Int arithmetic, evaluated left to right:
        // (index % sampleWidth) * width / sampleWidth.
        let x = (index % sample_width).wrapping_mul(width) / sample_width;
        let y = (index / sample_width).wrapping_mul(height) / sample_height;
        let pixel = pixel_at(x, y);
        if pixel >> 24 < 128 {
            continue;
        }
        let color = pixel | 0xFF000000;
        match index_of.get(&color) {
            Some(&i) => counts[i].1 += 1,
            None => {
                index_of.insert(color, counts.len());
                counts.push((color, 1));
            }
        }
    }
    if counts.is_empty() {
        return Color::from_argb(ARTWORK_FALLBACK_SEED_COLOR.argb);
    }
    // Kotlin: Score.score(colors, fallbackColorArgb =
    // ArtworkFallbackSeedColor.toArgb()).first() with the transformer
    // defaults desired = 4, filter = true.
    let ranked = Score::score_with(&counts, 4, ARTWORK_FALLBACK_SEED_COLOR.argb, true);
    // The ported Score appends the fallback when no color was chosen, so the
    // list is never empty (same guarantee as the Java original).
    Color::from_argb(ranked[0])
}

#[cfg(test)]
mod tests {
    use super::super::data::METROLIST_TYPOGRAPHY;
    use super::*;
    use std::cell::RefCell;

    const SEED: u32 = 0xFF6750A4;

    fn assert_same_roles(a: &DynamicScheme, b: &DynamicScheme) {
        for role in Role::ALL {
            assert_eq!(
                a.role_argb(role),
                b.role_argb(role),
                "role {:?} differs",
                role.name()
            );
        }
    }

    #[test]
    fn generated_color_scheme_maps_all_nine_styles_to_their_variant() {
        let seed = Color::from_argb(SEED);
        let hct = Hct::from_int(SEED);
        let seeds = [hct];
        let cases: [(PaletteStyle, DynamicScheme); 9] = [
            (
                PaletteStyle::TonalSpot,
                DynamicScheme::tonal_spot(
                    &seeds,
                    true,
                    0.0,
                    SpecVersion::Spec2025,
                    Platform::Phone,
                ),
            ),
            (
                PaletteStyle::Neutral,
                DynamicScheme::neutral(&seeds, true, 0.0, SpecVersion::Spec2025, Platform::Phone),
            ),
            (
                PaletteStyle::Vibrant,
                DynamicScheme::vibrant(&seeds, true, 0.0, SpecVersion::Spec2025, Platform::Phone),
            ),
            (
                PaletteStyle::Expressive,
                DynamicScheme::expressive(
                    &seeds,
                    true,
                    0.0,
                    SpecVersion::Spec2025,
                    Platform::Phone,
                ),
            ),
            (
                PaletteStyle::Rainbow,
                DynamicScheme::rainbow(&seeds, true, 0.0, SpecVersion::Spec2025, Platform::Phone),
            ),
            (
                PaletteStyle::FruitSalad,
                DynamicScheme::fruit_salad(
                    &seeds,
                    true,
                    0.0,
                    SpecVersion::Spec2025,
                    Platform::Phone,
                ),
            ),
            (
                PaletteStyle::Monochrome,
                DynamicScheme::monochrome(
                    &seeds,
                    true,
                    0.0,
                    SpecVersion::Spec2025,
                    Platform::Phone,
                ),
            ),
            (
                PaletteStyle::Fidelity,
                DynamicScheme::fidelity(&seeds, true, 0.0, SpecVersion::Spec2025, Platform::Phone),
            ),
            (
                PaletteStyle::Content,
                DynamicScheme::content(&seeds, true, 0.0, SpecVersion::Spec2025, Platform::Phone),
            ),
        ];
        for (style, expected) in &cases {
            let actual = generated_color_scheme(seed, true, *style, 0.0);
            assert_same_roles(&actual, expected);
        }
    }

    #[test]
    fn theme_color_scheme_matches_direct_constructor_for_fixed_styles() {
        let seed = Color::from_argb(SEED);
        for style in [
            ThemePaletteStyle::TonalSpot,
            ThemePaletteStyle::Vibrant,
            ThemePaletteStyle::Monochrome,
            ThemePaletteStyle::Content,
        ] {
            for is_dark in [false, true] {
                let actual = theme_color_scheme(seed, is_dark, style, 0.0, false);
                let resolved =
                    resolve_palette_style(style, None, false, is_artwork_fallback_seed(seed));
                let expected = generated_color_scheme(seed, is_dark, resolved, 0.0);
                assert_same_roles(&actual, &expected);
            }
        }
    }

    #[test]
    fn dynamic_style_without_artwork_is_tonal_spot() {
        let seed = Color::from_argb(SEED);
        let actual = theme_color_scheme(seed, true, ThemePaletteStyle::Dynamic, 0.0, false);
        let expected = DynamicScheme::tonal_spot(
            &[Hct::from_int(SEED)],
            true,
            0.0,
            SpecVersion::Spec2025,
            Platform::Phone,
        );
        assert_same_roles(&actual, &expected);
    }

    #[test]
    fn dynamic_style_with_artwork_follows_chroma_thresholds() {
        // High-chroma seed (red) -> Vibrant.
        let red = Color::from_argb(0xFFFF0000);
        assert!(Hct::from_int(red.argb).chroma() >= 48.0);
        let actual = theme_color_scheme(red, true, ThemePaletteStyle::Dynamic, 0.0, true);
        let expected = DynamicScheme::vibrant(
            &[Hct::from_int(red.argb)],
            true,
            0.0,
            SpecVersion::Spec2025,
            Platform::Phone,
        );
        assert_same_roles(&actual, &expected);

        // Low-chroma seed (mid gray) -> Neutral.
        let gray = Color::from_argb(0xFF808080);
        assert!(Hct::from_int(gray.argb).chroma() < 24.0);
        let actual = theme_color_scheme(gray, true, ThemePaletteStyle::Dynamic, 0.0, true);
        let expected = DynamicScheme::neutral(
            &[Hct::from_int(gray.argb)],
            true,
            0.0,
            SpecVersion::Spec2025,
            Platform::Phone,
        );
        assert_same_roles(&actual, &expected);

        // The artwork fallback seed maps to Monochrome regardless of chroma.
        let fallback = Color::from_argb(ARTWORK_FALLBACK_SEED_COLOR.argb);
        let actual = theme_color_scheme(fallback, true, ThemePaletteStyle::Dynamic, 0.0, true);
        let expected = DynamicScheme::monochrome(
            &[Hct::from_int(fallback.argb)],
            true,
            0.0,
            SpecVersion::Spec2025,
            Platform::Phone,
        );
        assert_same_roles(&actual, &expected);
    }

    #[test]
    fn dynamic_style_with_artwork_mid_chroma_is_tonal_spot() {
        // Find a seed whose chroma lands in [24, 48) and expect TonalSpot.
        let mut mid = None;
        for candidate in [
            0xFF6750A4u32,
            0xFF7D5260,
            0xFF4A5D8A,
            0xFF8A6D3B,
            0xFF5B8A72,
            0xFF9A7BB0,
        ] {
            let chroma = Hct::from_int(candidate).chroma();
            if (24.0..48.0).contains(&chroma) {
                mid = Some(candidate);
                break;
            }
        }
        let mid = mid.expect("test candidates should include a mid-chroma color");
        let actual = theme_color_scheme(
            Color::from_argb(mid),
            true,
            ThemePaletteStyle::Dynamic,
            0.0,
            true,
        );
        let expected = DynamicScheme::tonal_spot(
            &[Hct::from_int(mid)],
            true,
            0.0,
            SpecVersion::Spec2025,
            Platform::Phone,
        );
        assert_same_roles(&actual, &expected);
    }

    fn gray_roles(color: Color) -> ColorSchemeRoles {
        ColorSchemeRoles {
            primary: color,
            on_primary: color,
            primary_container: color,
            on_primary_container: color,
            secondary_container: color,
            on_secondary_container: color,
            background: color,
            on_background: color,
            surface: color,
            on_surface: color,
            on_surface_variant: color,
            surface_variant: color,
            surface_dim: color,
            surface_bright: color,
            surface_container_lowest: color,
            surface_container_low: color,
            surface_container: color,
            surface_container_high: color,
            surface_container_highest: color,
        }
    }

    #[test]
    fn legibility_fallback_decision_matches_kotlin() {
        let non_default = Color::from_argb(0xFFFF0000);
        let default = Color::from_argb(DEFAULT_THEME_COLOR.argb);
        // A real generated default-seed scheme is legible (sanity check that
        // the fallback rarely triggers in practice).
        let real = DynamicScheme::tonal_spot(
            &[Hct::from_int(DEFAULT_THEME_COLOR.argb)],
            true,
            0.0,
            SpecVersion::Spec2025,
            Platform::Phone,
        );
        let real_roles = scheme_roles(&real);
        assert!(real_roles.is_legible(true));
        assert!(!needs_default_seed_fallback(non_default, &real_roles, true));
        assert!(!needs_default_seed_fallback(default, &real_roles, true));

        // Synthetic illegible roles (all mid gray: no contrast, and the
        // luminance ordering check fails for dark).
        let illegible = gray_roles(Color::from_argb(0xFF808080));
        assert!(!illegible.is_legible(true));
        assert!(needs_default_seed_fallback(non_default, &illegible, true));
        // Kotlin short-circuits on seed == DefaultThemeColor even when the
        // scheme is illegible.
        assert!(!needs_default_seed_fallback(default, &illegible, true));
    }

    #[test]
    fn theme_color_scheme_default_seed_returns_default_scheme() {
        // seed == DefaultThemeColor short-circuits the legibility fallback.
        let actual = theme_color_scheme(
            Color::from_argb(DEFAULT_THEME_COLOR.argb),
            true,
            ThemePaletteStyle::TonalSpot,
            0.0,
            false,
        );
        let expected = DynamicScheme::tonal_spot(
            &[Hct::from_int(DEFAULT_THEME_COLOR.argb)],
            true,
            0.0,
            SpecVersion::Spec2025,
            Platform::Phone,
        );
        assert_same_roles(&actual, &expected);
    }

    #[test]
    fn select_artwork_seed_color_rejects_non_positive_dimensions() {
        let pixel = |_: i32, _: i32| 0xFFFF0000u32;
        assert_eq!(
            select_artwork_seed_color(0, 10, pixel).argb,
            DEFAULT_THEME_COLOR.argb
        );
        assert_eq!(
            select_artwork_seed_color(10, -1, pixel).argb,
            DEFAULT_THEME_COLOR.argb
        );
    }

    #[test]
    fn select_artwork_seed_color_falls_back_when_all_pixels_transparent() {
        let pixel = |_: i32, _: i32| 0x00FF0000u32; // alpha 0 < 128
        assert_eq!(
            select_artwork_seed_color(4, 4, pixel).argb,
            ARTWORK_FALLBACK_SEED_COLOR.argb
        );
    }

    #[test]
    fn select_artwork_seed_color_alpha_boundary_and_opaque_forcing() {
        // alpha 127 is skipped -> fallback.
        let skipped = |_: i32, _: i32| 0x7FFF0000u32;
        assert_eq!(
            select_artwork_seed_color(1, 1, skipped).argb,
            ARTWORK_FALLBACK_SEED_COLOR.argb
        );
        // alpha 128 is kept and forced opaque (0x80FF0000 -> 0xFFFF0000).
        let kept = |_: i32, _: i32| 0x80FF0000u32;
        let expected = Score::score_with(
            &[(0xFFFF0000u32, 1)],
            4,
            ARTWORK_FALLBACK_SEED_COLOR.argb,
            true,
        )[0];
        assert_eq!(select_artwork_seed_color(1, 1, kept).argb, expected);
    }

    #[test]
    fn select_artwork_seed_color_samples_the_bounded_grid() {
        let calls = RefCell::new(Vec::new());
        let pixel = |x: i32, y: i32| {
            calls.borrow_mut().push((x, y));
            0xFF336699u32
        };
        // 256x256 -> 128x128 sample grid, 16384 requests.
        let _ = select_artwork_seed_color(256, 256, pixel);
        let calls = calls.borrow();
        assert_eq!(calls.len(), 128 * 128);
        // Kotlin formula: x = (index % sampleWidth) * width / sampleWidth,
        // y = (index / sampleWidth) * height / sampleHeight.
        assert_eq!(calls[0], (0, 0));
        assert_eq!(calls[1], (2, 0)); // (1 % 128) * 256 / 128
        assert_eq!(calls[128], (0, 2)); // (128 / 128) * 256 / 128
        assert_eq!(calls[128 * 128 - 1], (254, 254));
    }

    #[test]
    fn select_artwork_seed_color_small_image_samples_every_pixel() {
        let calls = RefCell::new(Vec::new());
        let pixel = |x: i32, y: i32| {
            calls.borrow_mut().push((x, y));
            0xFF336699u32
        };
        let _ = select_artwork_seed_color(100, 50, pixel);
        let calls = calls.borrow();
        assert_eq!(calls.len(), 100 * 50);
        assert_eq!(calls[0], (0, 0));
        assert_eq!(calls[1], (1, 0));
        assert_eq!(calls[100], (0, 1));
    }

    #[test]
    fn select_artwork_seed_color_counts_first_seen_and_scores() {
        // 2x2 image, row-major pixels [A, B, A, C]: sampling visits
        // (0,0)=A, (1,0)=B, (0,1)=A, (1,1)=C -> counts [(A,2),(B,1),(C,1)].
        const A: u32 = 0xFF336699;
        const B: u32 = 0xFFCC6633;
        const C: u32 = 0xFF33CC66;
        let pixels = [A, B, A, C];
        let pixel = |x: i32, y: i32| pixels[(y * 2 + x) as usize];
        let expected = Score::score_with(
            &[(A, 2), (B, 1), (C, 1)],
            4,
            ARTWORK_FALLBACK_SEED_COLOR.argb,
            true,
        )[0];
        assert_eq!(select_artwork_seed_color(2, 2, pixel).argb, expected);
    }

    #[test]
    fn typography_constant_is_linked_for_ui_consumers() {
        // Smoke check that the data module constants used by upcoming screen
        // slices are reachable through the theme module.
        assert_eq!(METROLIST_TYPOGRAPHY.body_large.font_size, 16.0);
    }
}
