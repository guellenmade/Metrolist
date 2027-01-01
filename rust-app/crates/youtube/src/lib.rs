//! YouTube/InnerTube crate.
//!
//! Contract scope (see `ARCHITECTURE.md`): the API surface the app needs
//! from Innertube (search, browse, player/stream URLs, library, history,
//! playlists, likes), lyrics providers and music recognition. The Kotlin
//! original uses the external InnerTubeX library (commit-pinned); the Rust
//! port defines its own client against a narrow [`client::HttpTransport`]
//! port so implementations can be mocked in tests. Authenticated endpoints
//! are tested with mocks/fixtures only, never claimed as live-verified.
//!
//! Currently implemented and tested:
//! * [`client`]: HTTP transport port, request/response types with the
//!   original's bounded-response limits, Innertube constants and the
//!   `InnerTubeClient` request builder/executor with a mock transport.
//! * [`parse`]: playlist-header parser verified against the original's
//!   fixtures.
//! * [`parse_album`]: album-header and availability parsers verified
//!   against the original's fixtures.
//! * [`parse_artist`]: artist-audience parsers (subscriber/monthly-listener
//!   counts, locale-aware compact numbers) verified against the original's
//!   27 locale fixtures.
//! * [`transport_ureq`]: the real blocking HTTP transport (`UreqTransport`,
//!   ureq 3.x with rustls) implementing [`client::HttpTransport`], with the
//!   original's bounded-response strategy (`BoundedResponse.kt`).

pub mod client;
pub mod parse;
pub mod parse_album;
pub mod parse_artist;
pub mod transport_ureq;

pub use client::{
    HttpRequest, HttpResponse, HttpTransport, InnerTubeClient, TransportError,
    CLIENT_NAME_WEB_REMIX, CLIENT_VERSION_WEB_REMIX, FEED_RESPONSE_LIMIT, INNERTUBE_BASE_URL,
    PLAYER_NEXT_RESPONSE_LIMIT, SMALL_RESPONSE_LIMIT,
};
pub use parse::{parse_playlist_header, ParseError, PlaylistHeader};
pub use parse_album::{parse_album_header, parse_availability, AlbumHeader, AvailabilityInfo};
pub use parse_artist::{
    monthly_audience_text, monthly_listeners_count, parse_artist_audience, parse_audience_count,
    parse_monthly_listener_count, parse_subscriber_count, ArtistAudience, AudienceCount,
};
pub use transport_ureq::{UreqTransport, DEFAULT_CONNECT_TIMEOUT, DEFAULT_OVERALL_TIMEOUT};
