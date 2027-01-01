//! Slint UI crate.
//!
//! Hosts the Material-3-Expressive theme (dynamic color, light/dark/pure
//! black, typography, shapes, spacing, motion) and all screens. The theme
//! tokens are being ported from `shared/ui/theme` of the Kotlin original;
//! see `ARCHITECTURE.md` and `VISUAL_DIFFS.md` for the parity status.

slint::include_modules!();

pub mod home;
pub mod locale;
pub mod player_bar;
pub mod search;
pub mod shell;
pub mod theme;

pub use slint;
