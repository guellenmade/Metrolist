//! Domain models and shared contracts for the Metrolist Rust rewrite.
//!
//! This crate defines the platform-independent data types that all other
//! crates share. The model surface is aligned with the Kotlin original
//! (see `FEATURE_PARITY.md` and `docs/inventory/`); types marked as draft
//! are refined during the migration.

pub mod model;
pub mod video_type;

pub use model::*;
pub use video_type::{
    is_live_type, is_official_video_type, is_uploaded_type, is_video_type, parse_music_video_type,
    MusicVideoType,
};
