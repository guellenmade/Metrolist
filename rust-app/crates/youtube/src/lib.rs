//! YouTube/InnerTube crate.
//!
//! Contract scope (see `ARCHITECTURE.md`): the API surface the app needs from
//! InnerTube (search, browse, player/stream URLs, library, history, playlists,
//! likes), lyrics providers and music recognition. The Kotlin original uses
//! the external InnerTubeX library; the Rust port defines its own client
//! trait so implementations can be mocked in tests. Authenticated endpoints
//! are tested with mocks/fixtures only, never claimed as live-verified.
