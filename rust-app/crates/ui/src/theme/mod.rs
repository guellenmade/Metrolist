//! Material-3-Expressive theme tokens, ported from the Kotlin original
//! (`shared/src/commonMain/kotlin/com/metrolist/shared/ui/theme/`) and from
//! material-color-utilities (upstream revision
//! `bd811e4ca2ab94c4ce3cadc89c19b1820b9704b3`, as pinned by MaterialKolor
//! 6.1.0 which the original uses for dynamic color).
//!
//! * [`color`]: the HCT/CAM16 color science core (Cam16, ViewingConditions,
//!   Hct, HctSolver, ColorUtils, Contrast), verified against golden vectors
//!   dumped from the pinned Java reference and the upstream test suites.
//! * [`data`]: Metrolist's own theme data and pure logic — spacing, shape
//!   radii, typography metrics, palette-style resolution, pure black
//!   transformation and scheme legibility.
//! * [`palette`]: TonalPalette/CorePalette, Score and the Celebi quantizer
//!   (with Wu/Wsmeans internals of that revision), verified against the
//!   upstream tests and conformance golden data.
//! * [`scheme`]: dynamic scheme generation — ColorSpec SPEC_2025,
//!   DynamicScheme with all 59 golden-data roles, MaterialDynamicColors and
//!   the 9 scheme variants Metrolist's palette styles map to, verified
//!   bit-exact against the upstream role golden data and differential
//!   fuzzing against the pinned Java reference.

pub mod color;
pub mod data;
pub mod palette;
pub mod scheme;

pub use color::{Cam16, ColorUtils, Contrast, Hct, HctSolver, MathUtils, ViewingConditions};
pub use data::{
    contrast_ratio, dynamic_artwork_palette_style, resolve_palette_style, sanitize_contrast,
    validate_seed, Color, ColorSchemeRoles, FontWeight, MetrolistTypography, PaletteStyle,
    ShapeRadii, TextStyle, ThemePaletteStyle, ARTWORK_FALLBACK_SEED_COLOR, DEFAULT_THEME_COLOR,
    GRID_CELL_INSET, METROLIST_SHAPE_RADII, METROLIST_TYPOGRAPHY, MIN_CONTROL_CONTRAST,
    MIN_TEXT_CONTRAST, PURE_BLACK_ROLES,
};
pub use palette::{CorePalette, QuantizerCelebi, QuantizerResult, Score, TonalPalette};
pub use scheme::{
    ContrastCurve, DeltaConstraint, DislikeAnalyzer, DynamicScheme, MaterialDynamicColors,
    Platform, Role, SpecVersion, TemperatureCache, ToneDeltaPair, TonePolarity, Variant,
};
