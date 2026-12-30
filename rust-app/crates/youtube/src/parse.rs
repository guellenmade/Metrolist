//! Innertube browse-response parsers, ported from the Kotlin original.
//!
//! The first parser, [`parse_playlist_header`], reads the playlist header
//! (`musicResponsiveHeaderRenderer`) out of a browse response. It mirrors
//! `YouTubePlaylistParser.parsePlaylistSections` (`YouTubePlaylistParser.kt`)
//! and the text helpers of `YouTubeResponseParser.kt`, and is verified
//! against the original's fixtures in
//! `shared/src/desktopTest/resources/youtube/` (`PlaylistHeaderTest.kt`).
//!
//! Documented deviations from the original (not ported yet):
//! * Only `musicResponsiveHeaderRenderer` headers are read. The legacy
//!   `musicDetailHeaderRenderer` detail headers, the editable-header detail
//!   fallback and the microformat title fallback are missing.
//! * Owner detection ports the facepile label, the strapline text and the
//!   linked subtitle run. The collaborator engagement-panel label and the
//!   legacy detail-header subtitle fallback are missing.
//! * The header search descends into the whole document after the
//!   top-level `header` wrappers, so wrapped test captures (like the visitor
//!   fixture's `first` key) parse as well; the original searches `header`
//!   and the single/two-column browse results only.

use std::error::Error;
use std::fmt;

use serde_json::{Map, Value};

/// Playlist header metadata extracted from an Innertube browse response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistHeader {
    /// Playlist title (the `title` text of the header renderer).
    pub title: String,
    /// Owner or channel name when the header names one (facepile label,
    /// strapline text or linked subtitle run).
    pub owner: Option<String>,
    /// Raw song-count statistic text (for example `"16 tracks"`), selected
    /// from the header statistics like the original's `songCount`.
    pub song_count_text: Option<String>,
}

/// Why [`parse_playlist_header`] failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The response body was not valid JSON.
    InvalidJson(String),
    /// No `musicResponsiveHeaderRenderer` was found in the response.
    MissingHeader,
    /// The header renderer carried no readable title text.
    MissingTitle,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidJson(message) => write!(f, "invalid JSON response: {message}"),
            Self::MissingHeader => write!(f, "no musicResponsiveHeaderRenderer in response"),
            Self::MissingTitle => write!(f, "playlist header has no title text"),
        }
    }
}

impl Error for ParseError {}

/// Parses the playlist header out of an Innertube browse response body.
///
/// Mirrors the header fields of `YouTubePlaylistParser.parsePlaylistSections`
/// ported so far (see the module docs for the deviations). A response
/// without any header renderer — for example an unavailable playlist that
/// only carries a shelf — is an error, not an empty header.
///
/// # Errors
///
/// Returns [`ParseError::InvalidJson`] when the body is not valid JSON,
/// [`ParseError::MissingHeader`] when no `musicResponsiveHeaderRenderer`
/// exists in the response and [`ParseError::MissingTitle`] when the header
/// renderer has no title text.
pub fn parse_playlist_header(json: &str) -> Result<PlaylistHeader, ParseError> {
    let root: Value =
        serde_json::from_str(json).map_err(|error| ParseError::InvalidJson(error.to_string()))?;
    let header = find_header(&root).ok_or(ParseError::MissingHeader)?;
    let title = text_content(header.get("title")).ok_or(ParseError::MissingTitle)?;
    let owner = parse_owner(header);
    let song_count_text = parse_song_count(header, owner.as_deref());
    Ok(PlaylistHeader {
        title,
        owner,
        song_count_text,
    })
}

/// Finds the header renderer, top-level `header` wrappers first (like the
/// original's `response.header`), then anywhere in the document.
fn find_header(root: &Value) -> Option<&Value> {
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
        if let Some(renderer) = header
            .get("musicResponsiveHeaderRenderer")
            .filter(|renderer| renderer.is_object())
        {
            return Some(renderer);
        }
    }
    find_first_object(obj, "musicResponsiveHeaderRenderer")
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

/// Port of `YouTubeResponseParser.primitiveText`.
fn primitive_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// Port of `YouTubeResponseParser.runText`: `simpleText`, then the joined
/// `runs` text when non-blank, then the `text` primitive.
fn run_text(value: &Value) -> Option<String> {
    let obj = value.as_object()?;
    if let Some(simple) = obj.get("simpleText").and_then(primitive_text) {
        return Some(simple);
    }
    if let Some(runs) = obj.get("runs").and_then(Value::as_array) {
        let joined: String = runs
            .iter()
            .map(|run| run.get("text").and_then(primitive_text).unwrap_or_default())
            .collect();
        if !joined.trim().is_empty() {
            return Some(joined);
        }
    }
    obj.get("text").and_then(primitive_text)
}

/// Port of `YouTubeResponseParser.textContent`: primitive text, run text,
/// then the `content` primitive.
fn text_content(value: Option<&Value>) -> Option<String> {
    value
        .and_then(primitive_text)
        .or_else(|| value.and_then(run_text))
        .or_else(|| {
            value
                .and_then(|v| v.get("content"))
                .and_then(primitive_text)
        })
}

/// Whether the value (a text run) links somewhere, like the original's
/// `findFirstObject("browseEndpoint")` checks.
fn has_browse_endpoint(value: &Value) -> bool {
    value
        .as_object()
        .and_then(|obj| find_first_object(obj, "browseEndpoint"))
        .is_some()
}

/// Port of the original's `author` name detection: facepile label, strapline
/// text, then the first subtitle run with a browse endpoint. Blank names are
/// rejected like the original's `takeIf(String::isNotBlank)`.
fn parse_owner(header: &Value) -> Option<String> {
    let facepile_text = header
        .get("facepile")
        .and_then(Value::as_object)
        .and_then(|facepile| facepile.get("avatarStackViewModel"))
        .and_then(Value::as_object)
        .and_then(|stack| stack.get("text"));
    let strapline = header
        .get("straplineTextOne")
        .filter(|strapline| strapline.is_object());
    let linked_run = header
        .get("subtitle")
        .and_then(Value::as_object)
        .and_then(|subtitle| subtitle.get("runs"))
        .and_then(Value::as_array)
        .and_then(|runs| runs.iter().find(|run| has_browse_endpoint(run)));
    text_content(facepile_text)
        .or_else(|| text_content(strapline))
        .or_else(|| {
            linked_run
                .and_then(Value::as_object)
                .and_then(|run| run.get("text"))
                .and_then(primitive_text)
        })
        .filter(|name| !name.trim().is_empty())
}

/// Splits a metadata text on the `•`/`·` separators, trimming the parts and
/// dropping empty ones (the original's `metadataParts`).
fn split_metadata(text: &str) -> Vec<String> {
    text.split(['•', '·'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

/// [`split_metadata`] applied to an element's text content.
fn metadata_parts(value: Option<&Value>) -> Vec<String> {
    text_content(value)
        .map(|text| split_metadata(&text))
        .unwrap_or_default()
}

/// The subtitle runs without a browse endpoint, joined like the original's
/// `statistics`; `None` when the subtitle has no runs array, in which case
/// the original reads the subtitle element itself.
fn subtitle_runs_joined(header: &Value) -> Option<String> {
    let runs = header
        .get("subtitle")
        .and_then(Value::as_object)
        .and_then(|subtitle| subtitle.get("runs"))
        .and_then(Value::as_array)?;
    Some(
        runs.iter()
            .filter(|run| !has_browse_endpoint(run))
            .map(|run| run.get("text").and_then(primitive_text).unwrap_or_default())
            .collect(),
    )
}

/// Port of the original's `statistics`: subtitle parts (linked runs removed,
/// parts without digits or pure digit parts like years dropped) plus the
/// `secondSubtitle` parts, each without the owner name. `char::is_numeric`
/// is the std closest to Kotlin's `Char::isDigit` used there.
fn statistics(header: &Value, owner: Option<&str>) -> Vec<String> {
    let subtitle_parts: Vec<String> = match subtitle_runs_joined(header) {
        Some(joined) => split_metadata(&joined),
        None => metadata_parts(header.get("subtitle")),
    };
    let mut all: Vec<String> = subtitle_parts
        .into_iter()
        .filter(|part| {
            Some(part.as_str()) != owner
                && part.chars().any(char::is_numeric)
                && !part.chars().all(char::is_numeric)
        })
        .collect();
    all.extend(metadata_parts(header.get("secondSubtitle")));
    all.retain(|part| Some(part.as_str()) != owner);
    all
}

/// Port of the original's `songCount`: the second-to-last statistic when
/// there are several (views, tracks, duration order), else the first one.
fn parse_song_count(header: &Value, owner: Option<&str>) -> Option<String> {
    let stats = statistics(header, owner);
    let index = if stats.len() > 1 { stats.len() - 2 } else { 0 };
    stats.get(index).cloned()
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
    fn parses_album_header() {
        let header = parse_playlist_header(&fixture("playlist-header-album.json")).unwrap();
        assert_eq!(header.title, "WOOF.");
        assert_eq!(header.owner.as_deref(), Some("Fat Dog"));
        assert_eq!(header.song_count_text.as_deref(), Some("9 songs"));
    }

    #[test]
    fn parses_curated_header() {
        let header = parse_playlist_header(&fixture("playlist-header-curated.json")).unwrap();
        assert_eq!(header.title, "All-Time Hip Hop Hits");
        assert_eq!(header.owner.as_deref(), Some("YouTube Music"));
        assert_eq!(header.song_count_text.as_deref(), Some("265 songs"));
    }

    #[test]
    fn parses_large_header() {
        let header = parse_playlist_header(&fixture("playlist-header-large.json")).unwrap();
        assert_eq!(
            header.title,
            "Top 500 Songs of the 80s - Best Pop & Rock Music Playlist"
        );
        assert_eq!(header.owner.as_deref(), Some("Redlist - Music Charts"));
        assert_eq!(header.song_count_text.as_deref(), Some("500 tracks"));
    }

    #[test]
    fn parses_user_header() {
        let header = parse_playlist_header(&fixture("playlist-header-user.json")).unwrap();
        assert_eq!(header.title, "WOOF");
        assert_eq!(header.owner.as_deref(), Some("Hann"));
        assert_eq!(header.song_count_text.as_deref(), Some("16 tracks"));
    }

    #[test]
    fn parses_visitor_header_without_owner_or_count() {
        // The visitor fixture wraps the response in a capture key (`first`)
        // and its header renderer carries only a title.
        let header = parse_playlist_header(&fixture("playlist-header-visitor.json")).unwrap();
        assert_eq!(header.title, "Playlist");
        assert_eq!(header.owner, None);
        assert_eq!(header.song_count_text, None);
    }

    #[test]
    fn parses_header_under_response_header_wrappers() {
        // Mirrors `PlaylistHeaderTest.straplineAndEditableHeadersKeepCreatorEndpointsAndArtwork`:
        // the same renderer also arrives wrapped in `header` objects.
        let root: Value = serde_json::from_str(&fixture("playlist-header-album.json")).unwrap();
        let renderer =
            find_first_object(root.as_object().unwrap(), "musicResponsiveHeaderRenderer").unwrap();
        for wrapped in [
            serde_json::json!({"header": {"musicResponsiveHeaderRenderer": renderer}}),
            serde_json::json!({"header": {"musicEditablePlaylistDetailHeaderRenderer": {"header": {"musicResponsiveHeaderRenderer": renderer}}}}),
        ] {
            let header = parse_playlist_header(&wrapped.to_string()).unwrap();
            assert_eq!(header.title, "WOOF.");
            assert_eq!(header.owner.as_deref(), Some("Fat Dog"));
            assert_eq!(header.song_count_text.as_deref(), Some("9 songs"));
        }
    }

    #[test]
    fn rejects_invalid_json() {
        assert!(matches!(
            parse_playlist_header("this is not json"),
            Err(ParseError::InvalidJson(_))
        ));
    }

    #[test]
    fn rejects_response_without_header() {
        // The unavailable-playlist fixture only carries a shelf renderer.
        assert_eq!(
            parse_playlist_header(&fixture("unavailable-playlist.json")),
            Err(ParseError::MissingHeader)
        );
    }

    #[test]
    fn rejects_header_without_title() {
        let json = r#"{"contents":{"twoColumnBrowseResultsRenderer":{"tabs":[{"tabRenderer":{"content":{"sectionListRenderer":{"contents":[{"musicResponsiveHeaderRenderer":{"subtitle":{"runs":[{"text":"Playlist"}]}}}]}}}}]}}}"#;
        assert_eq!(parse_playlist_header(json), Err(ParseError::MissingTitle));
    }
}
