//! Home screen data loading: anonymous Innertube `browse` fetch through the
//! ported `UreqTransport`/`InnerTubeClient`, parsed with the verified
//! `parse_home_shelves` (including the desktop `FEmusic_library*` filter)
//! and flattened into the Slint row model.
//!
//! The Innertube API key below is the **public WEB_REMIX web client key**
//! embedded in the public `ytcfg` of `https://music.youtube.com/` (same
//! category as the committed `CLIENT_VERSION_WEB_REMIX` in the youtube
//! crate and documented in `crates/youtube/fixtures/README.md`). It
//! identifies the public web client, not a user; no cookies, tokens or
//! visitor data are used. The client version is the one captured from the
//! same `ytcfg` on 2027-01-01.

use metrolist_youtube::{
    parse_home_shelves, BrowseShelf, InnerTubeClient, ParseError, TransportError, UreqTransport,
    CLIENT_NAME_WEB_REMIX,
};
use slint::ComponentHandle;

use crate::locale::content_locale;
use crate::AppWindow;

/// Public WEB_REMIX web client key from the music.youtube.com `ytcfg`
/// (captured 2027-01-01). Public client identifier, not a secret.
pub const INNERTUBE_API_KEY: &str = "AIzaSyC9XL3ZjWddXya6X74dJoCTL-WEYFDNX30";

/// WEB_REMIX client version captured from the music.youtube.com `ytcfg` on
/// 2027-01-01 (newer than the youtube crate's baseline constant).
pub const LIVE_CLIENT_VERSION: &str = "1.20261213.16.00";

/// Browse id of the anonymous home feed.
pub const HOME_BROWSE_ID: &str = "FEmusic_home";

/// Row kinds of the flattened home model.
pub const ROW_SHELF_HEADER: i32 = 0;
pub const ROW_ITEM: i32 = 1;

/// Home screen states mirrored to Slint (`home-state` property).
pub const STATE_LOADING: i32 = 0;
pub const STATE_READY: i32 = 1;
pub const STATE_ERROR: i32 = 2;

/// Failure of the home data load.
#[derive(Debug)]
pub enum HomeError {
    /// The Innertube request failed.
    Transport(TransportError),
    /// The response could not be parsed.
    Parse(ParseError),
}

impl std::fmt::Display for HomeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(e) => write!(f, "home request failed: {e}"),
            Self::Parse(e) => write!(f, "home response parse failed: {e}"),
        }
    }
}

impl std::error::Error for HomeError {}

impl From<TransportError> for HomeError {
    fn from(e: TransportError) -> Self {
        Self::Transport(e)
    }
}

impl From<ParseError> for HomeError {
    fn from(e: ParseError) -> Self {
        Self::Parse(e)
    }
}

/// Fetches the anonymous home feed and parses it into shelves.
///
/// The content locale (`hl`/`gl`) is derived from the system locale
/// ([`content_locale`]); when underivable both are empty and the request
/// omits them (server default), never a hardcoded English fallback.
pub fn fetch_home_shelves() -> Result<Vec<BrowseShelf>, HomeError> {
    let (language, country) = content_locale();
    let client = InnerTubeClient::new(
        UreqTransport::new(),
        INNERTUBE_API_KEY,
        CLIENT_NAME_WEB_REMIX,
        LIVE_CLIENT_VERSION,
        language,
        country,
    );
    let body = client.browse(HOME_BROWSE_ID, None)?;
    Ok(parse_home_shelves(&body)?)
}

/// One row of the flattened home model shown in Slint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeRowData {
    /// [`ROW_SHELF_HEADER`] or [`ROW_ITEM`].
    pub kind: i32,
    pub title: String,
    pub subtitle: String,
}

/// Flattens parsed shelves into the row model: one header row per shelf
/// followed by its item rows (Slint has no nested models, so the carousel
/// structure is flattened; the horizontal carousel layout is a later polish
/// slice).
pub fn flatten_shelves(shelves: &[BrowseShelf]) -> Vec<HomeRowData> {
    let mut rows = Vec::new();
    for shelf in shelves {
        rows.push(HomeRowData {
            kind: ROW_SHELF_HEADER,
            title: shelf.title.clone(),
            subtitle: shelf.subtitle.clone().unwrap_or_default(),
        });
        for item in &shelf.items {
            rows.push(HomeRowData {
                kind: ROW_ITEM,
                title: item.title.clone(),
                subtitle: item.subtitle.clone().unwrap_or_default(),
            });
        }
    }
    rows
}

/// Converts flattened rows into the generated Slint `HomeRow` struct.
pub fn to_slint_rows(rows: Vec<HomeRowData>) -> Vec<crate::HomeRow> {
    rows.into_iter()
        .map(|row| crate::HomeRow {
            kind: row.kind,
            title: row.title.into(),
            subtitle: row.subtitle.into(),
        })
        .collect()
}

/// Loads the home feed on a background thread and pushes the rows into the
/// window's `home-rows` model on the event loop. Sets `home-state` to
/// [`STATE_READY`] on success or [`STATE_ERROR`] (with `home-error-detail`)
/// on failure. Must be called before `window.run()`; the fetch itself is
/// anonymous and read-only.
pub fn load_home(window: &AppWindow) {
    window.set_home_state(STATE_LOADING);
    let weak = window.as_weak();
    std::thread::spawn(move || {
        let result = fetch_home_shelves();
        // Forwards the result to the UI thread (Slint API pattern).
        let _ = weak.upgrade_in_event_loop(move |window| match result {
            Ok(shelves) => {
                let rows = to_slint_rows(flatten_shelves(&shelves));
                window.set_home_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
                window.set_home_state(STATE_READY);
            }
            Err(error) => {
                window.set_home_error_detail(error.to_string().into());
                window.set_home_state(STATE_ERROR);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Loads the anonymous home fixture captured on 2027-01-01 (sibling
    /// crate, read-only).
    fn fixture_body() -> String {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../youtube/fixtures/browse-home.json"
        );
        std::fs::read_to_string(path).expect("home fixture readable")
    }

    #[test]
    fn flatten_shelves_produces_header_then_item_rows() {
        let shelves = parse_home_shelves(&fixture_body()).expect("fixture parses");
        assert_eq!(shelves.len(), 3);
        let rows = flatten_shelves(&shelves);
        // 3 shelf headers + 28 items (fixture facts verified in the youtube
        // crate's parser tests).
        assert_eq!(rows.len(), 3 + 28);
        assert_eq!(rows[0].kind, ROW_SHELF_HEADER);
        assert_eq!(rows[0].title, "Party music");
        assert_eq!(rows[1].kind, ROW_ITEM);
        assert_eq!(rows[1].title, "Hip-Hop Classics");
        // Every shelf is followed by its items before the next header.
        let headers: Vec<usize> = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.kind == ROW_SHELF_HEADER)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(headers, vec![0, 11, 21]);
    }

    #[test]
    fn to_slint_rows_preserves_kinds_and_text() {
        let rows = vec![
            HomeRowData {
                kind: ROW_SHELF_HEADER,
                title: "Shelf".into(),
                subtitle: "Strapline".into(),
            },
            HomeRowData {
                kind: ROW_ITEM,
                title: "Item".into(),
                subtitle: String::new(),
            },
        ];
        let slint_rows = to_slint_rows(rows);
        assert_eq!(slint_rows.len(), 2);
        assert_eq!(slint_rows[0].kind, ROW_SHELF_HEADER);
        assert_eq!(slint_rows[0].title.as_str(), "Shelf");
        assert_eq!(slint_rows[0].subtitle.as_str(), "Strapline");
        assert_eq!(slint_rows[1].kind, ROW_ITEM);
        assert_eq!(slint_rows[1].subtitle.as_str(), "");
    }

    #[test]
    fn flatten_empty_shelves_is_empty() {
        assert!(flatten_shelves(&[]).is_empty());
    }

    /// Opt-in live test: fetches the real anonymous home feed from
    /// music.youtube.com (read-only, no cookies/auth). Run manually with
    /// `cargo test -p metrolist-ui -- --ignored home_live`.
    /// Plain `#[ignore]` because the reason-string form needs Rust 1.88
    /// (workspace MSRV is 1.85).
    #[test]
    #[ignore]
    fn home_live_fetch_returns_shelves() {
        let shelves = fetch_home_shelves().expect("live anonymous home fetch");
        assert!(!shelves.is_empty(), "live home feed should have shelves");
        let rows = flatten_shelves(&shelves);
        assert!(rows.iter().any(|row| row.kind == ROW_ITEM));
    }
}
