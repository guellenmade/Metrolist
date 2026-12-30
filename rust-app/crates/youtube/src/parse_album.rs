//! Innertube album-header and availability parsers, ported from the Kotlin original.
//!
//! The parsers read the real renderer structures of the original's fixtures
//! in `shared/src/desktopTest/resources/youtube/` and mirror:
//! * [`parse_album_header`]: the header fields of
//!   `YouTubeAlbumParser.parseAlbumHeader` (`YouTubeAlbumParser.kt`),
//!   verified against `greyed-album.json` (`GreyedAlbumTest.kt`).
//! * [`parse_availability`]: the page-level signal of
//!   `YouTubePlaylistParser.hasPlaylistHeader` (`YouTubePlaylistParser.kt`)
//!   combined with the greyness check of `YouTubeItemParser.isUnavailable`
//!   (`YouTubeItemParser.kt`), verified against `unavailable-playlist.json`
//!   and `unavailable-playlist-continuation.json`
//!   (`UnavailablePlaylistTest.kt`).
//!
//! Documented deviations from the original:
//! * The header search descends into the whole document after the top-level
//!   `header` wrappers (like [`crate::parse`]), so wrapped test captures
//!   parse as well; the original searches `header` and the single/two-column
//!   browse results only.
//! * [`parse_album_header`] reports a missing title as
//!   [`ParseError::MissingTitle`]; the original defaults the album title to
//!   an empty string.
//! * The album year is the raw last subtitle run text like the original's
//!   `parseAlbumHeader`; the original's `getAlbumYear` only later trims it
//!   and parses it as a number. Blank text is returned as `None` here.
//! * Only the first artist name is returned; the original collects a list.
//! * [`parse_availability`] is a new API the original does not offer as a
//!   standalone function. `is_available` ports `hasPlaylistHeader`: a browse
//!   response without any header renderer is the original's signal for an
//!   unavailable or alert-only playlist page. `unavailable_reason` reports
//!   the title text of the first row marked
//!   `MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT`; the fixtures carry no
//!   explicit unavailability message, and genuinely unavailable rows use
//!   placeholder titles such as `Deleted video` or `Private video` (see
//!   `UnavailablePlaylistTest.kt`), which then surface as the reason.
//!   Continuation responses never carry a header renderer, so their verdict
//!   is always `is_available = false` by construction.
//! * The shared [`ParseError`] is reused from [`crate::parse`]; its display
//!   texts mention playlists, the same variants serve album headers here.

use serde_json::{Map, Value};

use crate::parse::ParseError;

/// Album header metadata extracted from an Innertube browse response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumHeader {
    /// Album title (the first `title` run text, then `simpleText`).
    pub title: String,
    /// First artist name when the header names one (the even
    /// `straplineTextOne` runs, else a linked `subtitle` run like the
    /// original).
    pub artist: Option<String>,
    /// Raw year text (the last `subtitle` run text, like the original's
    /// `parseAlbumHeader`; callers parse it as a number like
    /// `getAlbumYear` does).
    pub year: Option<String>,
}

/// Availability verdict for a playlist or album browse response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailabilityInfo {
    /// Whether the response carries a header renderer (port of the
    /// original's `hasPlaylistHeader`). Header-less responses are the
    /// original's signal for an unavailable playlist page.
    pub is_available: bool,
    /// Title text of the first row marked
    /// `MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT` when the response is
    /// unavailable; `None` when the response is available, no row is marked
    /// greyed or no marked row carries title text.
    pub unavailable_reason: Option<String>,
}

/// Parses the album header out of an Innertube browse response body.
///
/// Mirrors the header fields of `YouTubeAlbumParser.parseAlbumHeader`
/// ported so far (see the module docs for the deviations).
///
/// # Errors
///
/// Returns [`ParseError::InvalidJson`] when the body is not valid JSON,
/// [`ParseError::MissingHeader`] when no header renderer exists in the
/// response and [`ParseError::MissingTitle`] when the header renderer has
/// no readable title text.
pub fn parse_album_header(json: &str) -> Result<AlbumHeader, ParseError> {
    let root: Value =
        serde_json::from_str(json).map_err(|error| ParseError::InvalidJson(error.to_string()))?;
    let header = find_header(&root).ok_or(ParseError::MissingHeader)?;
    let title = album_title(header).ok_or(ParseError::MissingTitle)?;
    let artist = parse_artist(header);
    let year = parse_year(header);
    Ok(AlbumHeader {
        title,
        artist,
        year,
    })
}

/// Parses the availability verdict out of an Innertube browse response body.
///
/// See the module docs for the ported signals and the deviations. A response
/// without any header renderer and without greyed rows is unavailable with
/// no reason text, not an error.
///
/// # Errors
///
/// Returns [`ParseError::InvalidJson`] when the body is not valid JSON.
pub fn parse_availability(json: &str) -> Result<AvailabilityInfo, ParseError> {
    let root: Value =
        serde_json::from_str(json).map_err(|error| ParseError::InvalidJson(error.to_string()))?;
    let is_available = find_header(&root).is_some();
    let unavailable_reason = if is_available {
        None
    } else {
        first_greyed_row_title(&root)
    };
    Ok(AvailabilityInfo {
        is_available,
        unavailable_reason,
    })
}

/// Finds the header renderer, top-level `header` wrappers first (like the
/// original's `response.header`), then anywhere in the document. Besides
/// `musicResponsiveHeaderRenderer` the legacy `musicDetailHeaderRenderer`
/// and the editable-header wrapper count, like the original's
/// `hasPlaylistHeader` and `parseAlbumHeader` fallbacks.
fn find_header(root: &Value) -> Option<&Value> {
    const HEADER_KEYS: [&str; 3] = [
        "musicResponsiveHeaderRenderer",
        "musicDetailHeaderRenderer",
        "musicEditablePlaylistDetailHeaderRenderer",
    ];
    let obj = root.as_object()?;
    if let Some(header) = obj.get("header").and_then(Value::as_object) {
        if let Some(renderer) = header
            .get("musicEditablePlaylistDetailHeaderRenderer")
            .and_then(Value::as_object)
            .and_then(|editable| editable.get("header"))
            .and_then(Value::as_object)
            .and_then(|inner| inner.get("musicResponsiveHeaderRenderer"))
            .filter(|renderer| renderer.is_object())
        {
            return Some(renderer);
        }
        for key in HEADER_KEYS {
            if let Some(renderer) = header.get(key).filter(|renderer| renderer.is_object()) {
                return Some(renderer);
            }
        }
    }
    for key in HEADER_KEYS {
        if let Some(renderer) = find_first_object(obj, key) {
            return Some(renderer);
        }
    }
    None
}

/// Port of `YouTubeResponseParser.findFirstObject`: the direct `key` entry
/// first, then a depth-first search over object values and array items.
fn find_first_object<'a>(obj: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    if let Some(value) = obj.get(key) {
        if value.is_object() {
            return Some(value);
        }
    }
    for value in obj.values() {
        match value {
            Value::Object(nested) => {
                if let Some(found) = find_first_object(nested, key) {
                    return Some(found);
                }
            }
            Value::Array(items) => {
                for item in items {
                    if let Value::Object(nested) = item {
                        if let Some(found) = find_first_object(nested, key) {
                            return Some(found);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    None
}

/// Collects every object stored under `key`, depth-first in document order
/// (the direct `key` entry first, then nested object values and array
/// items, like the original's `findAllObjects`).
fn collect_renderers<'a>(obj: &'a Map<String, Value>, key: &str, out: &mut Vec<&'a Value>) {
    if let Some(value) = obj.get(key) {
        if value.is_object() {
            out.push(value);
        }
    }
    for value in obj.values() {
        match value {
            Value::Object(nested) => collect_renderers(nested, key, out),
            Value::Array(items) => {
                for item in items {
                    if let Value::Object(nested) = item {
                        collect_renderers(nested, key, out);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Port of `YouTubeResponseParser.primitiveText`.
fn primitive_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// Port of the original's album title: the first `title` run text, then
/// `simpleText`.
fn album_title(header: &Value) -> Option<String> {
    let title = header.get("title")?;
    if let Some(runs) = title.get("runs").and_then(Value::as_array) {
        if let Some(text) = runs
            .first()
            .and_then(|run| run.get("text"))
            .and_then(primitive_text)
        {
            return Some(text);
        }
    }
    title.get("simpleText").and_then(primitive_text)
}

/// Port of the original's `navigationEndpoint.browseEndpoint.browseId` read.
fn browse_id(run: &Value) -> Option<String> {
    run.get("navigationEndpoint")
        .and_then(Value::as_object)
        .and_then(|endpoint| endpoint.get("browseEndpoint"))
        .and_then(Value::as_object)
        .and_then(|browse| browse.get("browseId"))
        .and_then(primitive_text)
}

/// Whether a browse id names an artist, like the original's `UC` /
/// `FEmusic_library_privately_owned_artist` prefix checks.
fn is_artist_browse_id(id: &str) -> bool {
    id.starts_with("UC") || id.starts_with("FEmusic_library_privately_owned_artist")
}

/// Port of `YouTubeResponseParser.isMetadataSeparator`, applied to the
/// already trimmed name like the original's `name.trim().isMetadataSeparator()`.
fn is_metadata_separator(trimmed: &str) -> bool {
    trimmed.is_empty() || trimmed == "•" || trimmed == "&" || trimmed == ","
}

/// Port of the original's artist detection, first name only: the even
/// `straplineTextOne` runs with an artist browse id (or none at all), else
/// the first `subtitle` run with an artist browse id (or the third run).
/// A present but empty `straplineTextOne` runs array still selects the
/// strapline path, like the original's null check.
fn parse_artist(header: &Value) -> Option<String> {
    let strapline_runs = header
        .get("straplineTextOne")
        .and_then(Value::as_object)
        .and_then(|strapline| strapline.get("runs"))
        .and_then(Value::as_array);
    if let Some(runs) = strapline_runs {
        for (index, run) in runs.iter().enumerate() {
            if index % 2 != 0 {
                continue;
            }
            let Some(name) = run.get("text").and_then(primitive_text) else {
                continue;
            };
            let id_matches = browse_id(run)
                .as_deref()
                .map(is_artist_browse_id)
                .unwrap_or(true);
            if id_matches && !is_metadata_separator(name.trim()) {
                return Some(name);
            }
        }
        return None;
    }
    let subtitle_runs = header
        .get("subtitle")
        .and_then(Value::as_object)
        .and_then(|subtitle| subtitle.get("runs"))
        .and_then(Value::as_array)?;
    let artist_run = subtitle_runs
        .iter()
        .find(|run| {
            browse_id(run)
                .as_deref()
                .map(is_artist_browse_id)
                .unwrap_or(false)
        })
        .or_else(|| subtitle_runs.get(2))?;
    let name = artist_run.get("text").and_then(primitive_text)?;
    if is_metadata_separator(name.trim()) {
        None
    } else {
        Some(name)
    }
}

/// Port of the original's album year: the last `subtitle` run text. Blank
/// text is returned as `None` (the original keeps it and lets
/// `getAlbumYear` fail the number parse).
fn parse_year(header: &Value) -> Option<String> {
    let runs = header
        .get("subtitle")
        .and_then(Value::as_object)
        .and_then(|subtitle| subtitle.get("runs"))
        .and_then(Value::as_array)?;
    let text = runs.last()?.get("text").and_then(primitive_text)?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Port of the original's responsive-row title: the first flex column's
/// first run text, then its `simpleText`.
fn row_title(row: &Value) -> Option<String> {
    let column = row
        .get("flexColumns")?
        .as_array()?
        .first()?
        .get("musicResponsiveListItemFlexColumnRenderer")?;
    let text = column.get("text")?;
    if let Some(runs) = text.get("runs").and_then(Value::as_array) {
        if let Some(title) = runs
            .first()
            .and_then(|run| run.get("text"))
            .and_then(primitive_text)
        {
            return Some(title);
        }
    }
    text.get("simpleText").and_then(primitive_text)
}

/// The title text of the first row marked
/// `MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT` (the greyness check of the
/// original's `YouTubeItemParser.isUnavailable`), searching rows depth-first
/// in document order. `None` when no row is marked greyed or no marked row
/// carries non-blank title text.
fn first_greyed_row_title(root: &Value) -> Option<String> {
    let mut rows = Vec::new();
    if let Some(obj) = root.as_object() {
        collect_renderers(obj, "musicResponsiveListItemRenderer", &mut rows);
    }
    rows.iter().find_map(|row| {
        let policy = row
            .get("musicItemRendererDisplayPolicy")
            .and_then(primitive_text)?;
        if policy != "MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT" {
            return None;
        }
        row_title(row).filter(|title| !title.trim().is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads a fixture of the Kotlin original's desktop tests.
    fn fixture(name: &str) -> String {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../shared/src/desktopTest/resources/youtube/"
        );
        std::fs::read_to_string(format!("{dir}{name}"))
            .unwrap_or_else(|error| panic!("failed to read fixture {name}: {error}"))
    }

    #[test]
    fn parses_greyed_album_header() {
        let header = parse_album_header(&fixture("greyed-album.json")).unwrap();
        assert_eq!(header.title, "4 Your Eyez Only");
        assert_eq!(header.artist.as_deref(), Some("J. Cole"));
        assert_eq!(header.year.as_deref(), Some("2016"));
    }

    #[test]
    fn rejects_album_header_without_header_renderer() {
        // The unavailable-playlist fixture only carries a shelf renderer.
        assert_eq!(
            parse_album_header(&fixture("unavailable-playlist.json")),
            Err(ParseError::MissingHeader)
        );
    }

    #[test]
    fn rejects_album_header_without_title() {
        let json = r#"{"contents":{"twoColumnBrowseResultsRenderer":{"tabs":[{"tabRenderer":{"content":{"sectionListRenderer":{"contents":[{"musicResponsiveHeaderRenderer":{"subtitle":{"runs":[{"text":"Album"}]}}}]}}}}]}}}"#;
        assert_eq!(parse_album_header(json), Err(ParseError::MissingTitle));
    }

    #[test]
    fn rejects_invalid_json_album_header() {
        assert!(matches!(
            parse_album_header("this is not json"),
            Err(ParseError::InvalidJson(_))
        ));
    }

    #[test]
    fn parses_artist_from_linked_subtitle_run() {
        // Without `straplineTextOne` the original falls back to the first
        // subtitle run with an artist browse id.
        let json = r#"{"header":{"musicResponsiveHeaderRenderer":{"title":{"runs":[{"text":"Album"}]},"subtitle":{"runs":[{"text":"Album"},{"text":" • "},{"text":"Artist Name","navigationEndpoint":{"browseEndpoint":{"browseId":"UCabc"}}},{"text":" • "},{"text":"2001"}]}}}}"#;
        let header = parse_album_header(json).unwrap();
        assert_eq!(header.title, "Album");
        assert_eq!(header.artist.as_deref(), Some("Artist Name"));
        assert_eq!(header.year.as_deref(), Some("2001"));
    }

    #[test]
    fn parses_artist_from_third_subtitle_run_without_links() {
        // No linked run: the original reads the subtitle run at index 2.
        let json = r#"{"header":{"musicResponsiveHeaderRenderer":{"title":{"simpleText":"Single"},"subtitle":{"runs":[{"text":"Single"},{"text":" • "},{"text":"Artist Name"},{"text":" • "},{"text":"1999"}]}}}}"#;
        let header = parse_album_header(json).unwrap();
        assert_eq!(header.title, "Single");
        assert_eq!(header.artist.as_deref(), Some("Artist Name"));
        assert_eq!(header.year.as_deref(), Some("1999"));
    }

    #[test]
    fn rejects_non_artist_strapline_browse_ids_and_separators() {
        // A strapline run linked to a non-artist browse id is skipped like
        // the original's prefix check, and a separator name is rejected; a
        // present runs array still selects the strapline path, so the
        // subtitle fallback never runs (it would name "Fallback Name").
        let json = r#"{"header":{"musicResponsiveHeaderRenderer":{"title":{"runs":[{"text":"Mix"}]},"straplineTextOne":{"runs":[{"text":"Various","navigationEndpoint":{"browseEndpoint":{"browseId":"VL123"}}},{"text":" • "},{"text":"•"}]},"subtitle":{"runs":[{"text":"Mix"},{"text":" • "},{"text":"Fallback Name"},{"text":" • "},{"text":"2001"}]}}}}"#;
        let header = parse_album_header(json).unwrap();
        assert_eq!(header.artist, None);
        assert_eq!(header.year.as_deref(), Some("2001"));
    }

    #[test]
    fn parses_unavailable_playlist_availability() {
        let info = parse_availability(&fixture("unavailable-playlist.json")).unwrap();
        assert!(!info.is_available);
        assert_eq!(
            info.unavailable_reason.as_deref(),
            Some("Interpol - Obstacle 1 (Extended Version)")
        );
    }

    #[test]
    fn parses_greyed_album_as_available() {
        // The album page carries a header renderer; its greyed rows keep
        // their durations and stay playable like in `GreyedAlbumTest`.
        let info = parse_availability(&fixture("greyed-album.json")).unwrap();
        assert!(info.is_available);
        assert_eq!(info.unavailable_reason, None);
    }

    #[test]
    fn parses_unavailable_playlist_continuation() {
        // Continuation responses never carry a header renderer, so the
        // verdict is unavailable by construction (see the module docs); the
        // fixture parses and its first greyed row titles "scars".
        let info = parse_availability(&fixture("unavailable-playlist-continuation.json")).unwrap();
        assert!(!info.is_available);
        assert_eq!(info.unavailable_reason.as_deref(), Some("scars"));
    }

    #[test]
    fn rejects_invalid_json_availability() {
        assert!(matches!(
            parse_availability("this is not json"),
            Err(ParseError::InvalidJson(_))
        ));
    }

    #[test]
    fn parses_available_response_without_greyed_rows() {
        let json = r#"{"header":{"musicResponsiveHeaderRenderer":{"title":{"runs":[{"text":"Playlist"}]}}},"contents":[{"musicPlaylistShelfRenderer":{"contents":[{"musicResponsiveListItemRenderer":{"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Song"}]}}}]}}]}}]}"#;
        let info = parse_availability(json).unwrap();
        assert!(info.is_available);
        assert_eq!(info.unavailable_reason, None);
    }

    #[test]
    fn parses_headerless_response_without_greyed_rows() {
        let json = r#"{"contents":[{"musicPlaylistShelfRenderer":{"contents":[]}}]}"#;
        let info = parse_availability(json).unwrap();
        assert!(!info.is_available);
        assert_eq!(info.unavailable_reason, None);
    }

    #[test]
    fn parses_placeholder_title_as_unavailable_reason() {
        // Genuinely unavailable rows carry placeholder titles like the ones
        // in `UnavailablePlaylistTest`.
        let json = r#"{"contents":[{"musicPlaylistShelfRenderer":{"contents":[{"musicResponsiveListItemRenderer":{"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Deleted video"}]}}}],"musicItemRendererDisplayPolicy":"MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT"}}]}}]}"#;
        let info = parse_availability(json).unwrap();
        assert!(!info.is_available);
        assert_eq!(info.unavailable_reason.as_deref(), Some("Deleted video"));
    }
}
