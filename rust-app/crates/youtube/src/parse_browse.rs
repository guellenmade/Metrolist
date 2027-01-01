//! Home/browse carousel-shelf parser for anonymous WEB_REMIX browse
//! responses, ported from the Kotlin original.
//!
//! Ported from:
//! * `YouTubeBrowseOperations.getHomePageData` and
//!   `YouTubeResponseParser.processShelfToSections` / `sectionListRenderer`
//!   / `shelfNavigationEndpoint` (`YouTubeBrowseOperations.kt`,
//!   `YouTubeResponseParser.kt` under
//!   `shared/src/commonMain/kotlin/com/metrolist/shared/api/`) — section-list
//!   lookup and shelf title/subtitle/endpoint mapping.
//! * `YouTubeItemParser.parseTwoRowItem` / `browseItem` / `musicThumbnail`
//!   (`YouTubeItemParser.kt` in the same directory) — `musicTwoRowItemRenderer`
//!   item mapping and the page-type/browse-id type derivation.
//!
//! Verified against the anonymous capture `fixtures/browse-home.json`
//! (browseId `FEmusic_home`, captured 2027-01-01: one selected tab with a
//! `sectionListRenderer` holding three `musicCarouselShelfRenderer` carousels
//! with 28 `musicTwoRowItemRenderer` items).
//!
//! Project rule (desktop home): library and local-only sections are filtered
//! inside the parser, not left to the caller. Shelves and items whose browse
//! id starts with `FEmusic_library` (see [`is_library_browse_id`]) are
//! dropped, so the desktop home can never show them. Personal
//! recommendations and speed-dial carousels are not touched.
//!
//! Documented deviations from the original:
//! * Only `musicTwoRowItemRenderer` items are parsed;
//!   `musicResponsiveListItemRenderer`, `musicNavigationButtonRenderer`,
//!   `musicCategoryListItemRenderer` and `musicMultiRowListItemRenderer`
//!   items are skipped. Anonymous home carousels carry two-row items only.
//! * `musicCardShelfRenderer` sections are not ported.
//! * The full `extractMetadata` classification of subtitle runs (artists,
//!   album, duration, play counts) is not ported; the subtitle is the joined
//!   run text (port of `subtitleText`, without its non-breaking-space
//!   normalization).
//! * Podcast-episode detection via renderer flags is not ported: any item
//!   whose endpoint carries a video id maps to [`BrowseItemType::Song`].
//! * The Kotlin `HomeSection` fields `hasTitle`, `isListStyle`, `isMultiRow`,
//!   `numItemsPerColumn`, `isResponsiveList`, `isPersonal`, `continuation`
//!   and the header thumbnail are not ported. Like the original, shelves
//!   without parseable items are dropped (`items.isNotEmpty()` check).
//! * The chip cloud (mood chips) and the section-list continuation token are
//!   not parsed; only the shelves are returned.
//! * [`BrowseItem::playlist_id`] (from the item menu's
//!   `watchPlaylistEndpoint`) is an addition the Kotlin home mapping does not
//!   expose on `HomeSection` items; it lets the desktop client play a
//!   carousel playlist directly.
//! * The `FEmusic_library*` filter is a project rule, not part of the Kotlin
//!   parser — the original even classifies `FEmusic_library_*` ids as
//!   playlist browse ids. The filter implements the desktop-home rule that
//!   no library/local-only sections may appear; "local-only" is
//!   operationalized as that prefix, the only local-only signal anonymous
//!   WEB_REMIX responses carry.
//! * Item titles are not trimmed (like the original's `firstRunText`); some
//!   fixture titles carry leading or trailing spaces.
//! * The shared [`ParseError`] is reused from [`crate::parse`]; only
//!   [`ParseError::InvalidJson`] applies here. A valid JSON response without
//!   shelves yields an empty list, like the original's empty
//!   `HomePageData.sections`, not an error.

use serde_json::{Map, Value};

use crate::parse::ParseError;

/// The kind of a carousel item, derived like the original's
/// `YouTubeItemParser.browseItem` when-clause (page-type checks use
/// `contains` like that file's private helpers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowseItemType {
    /// A playable song: the item endpoint carries a `watchEndpoint` video id.
    Song,
    /// A podcast episode (`MPED` browse id, non-music-audio-track or
    /// podcast-episode page type).
    Episode,
    /// A podcast show (`MPSP` browse id or podcast page type).
    Podcast,
    /// An artist (`UC` browse id or artist/user-channel page type).
    Artist,
    /// An album (`MPREb`/`release_detail` browse id or album page type).
    Album,
    /// A playlist (playlist page type or `VL`/`PL`/`RD`/`LM:` /
    /// `FEmusic_library_` browse id).
    Playlist,
    /// Any other browsable entity (the original's generic `BrowseItem`).
    Other,
}

/// A single item of a home carousel shelf (`musicTwoRowItemRenderer`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowseItem {
    /// Item title (the first `title` run text, then `simpleText`, then a
    /// primitive title; not trimmed, like the original's `firstRunText`).
    pub title: String,
    /// Joined subtitle run text, trimmed (artist names for playlist
    /// carousels); `None` when the item has no subtitle runs.
    pub subtitle: Option<String>,
    /// Browse id of the item's `browseEndpoint`, when the item links to a
    /// browse page.
    pub browse_id: Option<String>,
    /// Browse params of the item's `browseEndpoint`, when present.
    pub params: Option<String>,
    /// Video id of the item's `watchEndpoint`, when the item is playable.
    pub video_id: Option<String>,
    /// Playlist id from the item menu's `watchPlaylistEndpoint`; an addition
    /// over the original (see the module docs).
    pub playlist_id: Option<String>,
    /// Largest thumbnail URL with the size suffix swapped to `s0` (port of
    /// `musicThumbnail`/`withThumbnailSize`).
    pub thumbnail_url: Option<String>,
    /// Derived item kind.
    pub item_type: BrowseItemType,
}

/// A home carousel shelf (`musicCarouselShelfRenderer` and the other shelf
/// renderers the original's `processShelfToSections` accepts).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowseShelf {
    /// Shelf title (the shelf `title` text, then the carousel header title,
    /// then the grid header title; empty when the shelf has none, like the
    /// original's `title.orEmpty()`).
    pub title: String,
    /// Shelf strapline from the carousel header, when present.
    pub subtitle: Option<String>,
    /// Browse id of the shelf's "more content" endpoint, when present.
    pub browse_id: Option<String>,
    /// Browse params of the shelf endpoint, when present.
    pub params: Option<String>,
    /// Parsed items, already cleared of library items (project rule).
    pub items: Vec<BrowseItem>,
}

/// Whether a browse id belongs to the library/local-only areas that must
/// never show on the desktop home (project rule, see the module docs).
pub fn is_library_browse_id(browse_id: &str) -> bool {
    browse_id.starts_with("FEmusic_library")
}

/// Parses the carousel shelves out of an anonymous WEB_REMIX browse response
/// body (home feed, `browseId = "FEmusic_home"`).
///
/// Mirrors `YouTubeBrowseOperations.getHomePageData`'s section mapping as
/// ported so far (see the module docs for the deviations). Library shelves
/// and library items are filtered out inside the parser (project rule).
///
/// # Errors
///
/// Returns [`ParseError::InvalidJson`] when the body is not valid JSON. A
/// valid response without any shelf yields `Ok(vec![])`.
pub fn parse_home_shelves(json: &str) -> Result<Vec<BrowseShelf>, ParseError> {
    let root: Value =
        serde_json::from_str(json).map_err(|error| ParseError::InvalidJson(error.to_string()))?;
    let mut shelves = Vec::new();
    if let Some(section_list) = find_section_list(&root) {
        if let Some(contents) = section_list.get("contents").and_then(Value::as_array) {
            for element in contents {
                process_shelf_element(element, &mut shelves);
            }
        }
    }
    Ok(shelves)
}

/// Port of `YouTubeResponseParser.sectionListRenderer`: the primary section
/// list (single-column tabs, two-column tabs, bare `sectionListRenderer`),
/// then the secondary contents, then a continuation section list.
fn find_section_list(root: &Value) -> Option<&Value> {
    let contents = root.get("contents");
    let primary = contents
        .and_then(|c| c.get("singleColumnBrowseResultsRenderer"))
        .and_then(|renderer| tab_section_list(renderer, true))
        .or_else(|| {
            contents
                .and_then(|c| c.get("twoColumnBrowseResultsRenderer"))
                .and_then(|renderer| tab_section_list(renderer, true))
        })
        .or_else(|| {
            contents
                .and_then(|c| c.get("sectionListRenderer"))
                .filter(|list| list.is_object())
        });
    primary
        .or_else(|| {
            contents
                .and_then(|c| c.get("twoColumnBrowseResultsRenderer"))
                .and_then(|c| c.get("secondaryContents"))
                .and_then(|secondary| secondary.get("sectionListRenderer"))
                .filter(|list| list.is_object())
        })
        .or_else(|| {
            root.get("continuationContents")
                .and_then(|c| c.get("sectionListContinuation"))
                .filter(|list| list.is_object())
        })
}

/// Port of `YouTubeResponseParser.tabSectionList` with `tabIndex = 0`: the
/// selected tab when `prefer_selected`, else the first tab.
fn tab_section_list(renderer: &Value, prefer_selected: bool) -> Option<&Value> {
    let tabs = renderer.get("tabs")?.as_array()?;
    let selected = if prefer_selected {
        tabs.iter().find(|tab| {
            tab.get("tabRenderer")
                .and_then(|t| t.get("selected"))
                .and_then(Value::as_bool)
                == Some(true)
        })
    } else {
        None
    };
    selected
        .or_else(|| tabs.first())?
        .get("tabRenderer")?
        .get("content")?
        .get("sectionListRenderer")
        .filter(|list| list.is_object())
}

/// Port of `YouTubeResponseParser.processShelfToSections` for the shelf
/// shapes anonymous home feeds use. Library shelves and shelves without
/// parseable items are dropped.
fn process_shelf_element(element: &Value, shelves: &mut Vec<BrowseShelf>) {
    let Some(obj) = element.as_object() else {
        return;
    };

    // An itemSectionRenderer wraps further section elements.
    if let Some(item_section) = obj.get("itemSectionRenderer") {
        if let Some(contents) = item_section.get("contents").and_then(Value::as_array) {
            for child in contents {
                process_shelf_element(child, shelves);
            }
        }
        return;
    }

    // musicCardShelfRenderer sections are not ported (see the module docs).
    let shelf = [
        "musicShelfRenderer",
        "musicCarouselShelfRenderer",
        "musicImmersiveCarouselShelfRenderer",
        "musicPlaylistShelfRenderer",
        "gridRenderer",
        "musicCategoryListRenderer",
    ]
    .iter()
    .find_map(|key| obj.get(*key))
    .filter(|renderer| renderer.is_object());
    let Some(shelf) = shelf else {
        return;
    };

    let header = carousel_header(shelf);
    let title = shelf
        .get("title")
        .and_then(run_text)
        .or_else(|| header.and_then(|h| h.get("title")).and_then(run_text))
        .or_else(|| {
            shelf
                .get("header")
                .and_then(|h| h.get("gridHeaderRenderer"))
                .and_then(|grid| grid.get("title"))
                .and_then(run_text)
        })
        .unwrap_or_default();
    let subtitle = header.and_then(|h| h.get("strapline")).and_then(run_text);

    let endpoint = shelf_navigation_endpoint(shelf);
    let browse_id = endpoint.and_then(browse_id_of);
    let params = endpoint
        .and_then(browse_endpoint)
        .and_then(|browse| browse.get("params"))
        .and_then(primitive_text);

    // Project rule: never show library/local-only shelves on the desktop home.
    if let Some(id) = browse_id.as_deref() {
        if is_library_browse_id(id) {
            return;
        }
    }

    let items: Vec<BrowseItem> = shelf
        .get("contents")
        .or_else(|| shelf.get("items"))
        .and_then(Value::as_array)
        .map(|array| {
            array
                .iter()
                .filter_map(|item| {
                    item.get("musicTwoRowItemRenderer")
                        .filter(|renderer| renderer.is_object())
                })
                .filter_map(parse_two_row_item)
                .collect()
        })
        .unwrap_or_default();

    // Like the original, shelves without items are dropped.
    if items.is_empty() {
        return;
    }

    shelves.push(BrowseShelf {
        title,
        subtitle,
        browse_id,
        params,
        items,
    });
}

/// Port of `YouTubeResponseParser.carouselHeader`.
fn carousel_header(shelf: &Value) -> Option<&Value> {
    let header = shelf.get("header")?;
    [
        "musicCarouselShelfBasicHeaderRenderer",
        "musicImmersiveCarouselShelfBasicHeaderRenderer",
        "musicImmersiveCarouselShelfHeaderRenderer",
    ]
    .iter()
    .find_map(|key| header.get(*key))
    .filter(|renderer| renderer.is_object())
}

/// Port of `YouTubeResponseParser.shelfNavigationEndpoint`: the carousel
/// header's more-content button, then the shelf title run, then the carousel
/// header title run, then the grid header.
fn shelf_navigation_endpoint(shelf: &Value) -> Option<&Value> {
    let header = carousel_header(shelf);
    if let Some(endpoint) = header
        .and_then(|h| h.get("moreContentButton"))
        .and_then(|button| button.get("buttonRenderer"))
        .and_then(|renderer| renderer.get("navigationEndpoint"))
        .filter(|endpoint| endpoint.is_object())
    {
        return Some(endpoint);
    }
    if let Some(endpoint) = first_title_run_endpoint(shelf.get("title")) {
        return Some(endpoint);
    }
    if let Some(endpoint) = header.and_then(|h| first_title_run_endpoint(h.get("title"))) {
        return Some(endpoint);
    }
    let grid_header = shelf.get("header")?.get("gridHeaderRenderer")?;
    first_title_run_endpoint(grid_header.get("title")).or_else(|| {
        grid_header
            .get("callToActionButton")
            .and_then(|button| button.get("buttonRenderer"))
            .and_then(|renderer| renderer.get("navigationEndpoint"))
            .filter(|endpoint| endpoint.is_object())
    })
}

/// The `navigationEndpoint` of a title's first run, when present.
fn first_title_run_endpoint(title: Option<&Value>) -> Option<&Value> {
    title?
        .get("runs")?
        .as_array()?
        .first()?
        .get("navigationEndpoint")
        .filter(|endpoint| endpoint.is_object())
}

/// Port of `YouTubeItemParser.parseTwoRowItem` for carousel items. Returns
/// `None` when the item has no readable title, when it carries neither a
/// video id nor a browse id (the original drops such items via `mapNotNull`),
/// and when it is a library item (project rule).
fn parse_two_row_item(renderer: &Value) -> Option<BrowseItem> {
    let title = first_run_text(renderer.get("title"))?;
    let endpoint = item_endpoint(renderer);
    let browse_id = endpoint.and_then(browse_id_of);
    let params = endpoint
        .and_then(browse_endpoint)
        .and_then(|browse| browse.get("params"))
        .and_then(primitive_text);
    let video_id = endpoint
        .and_then(watch_endpoint)
        .and_then(|watch| watch.get("videoId"))
        .and_then(primitive_text);

    if browse_id.is_none() && video_id.is_none() {
        return None;
    }
    // Project rule: never show library/local-only items on the desktop home.
    if let Some(id) = browse_id.as_deref() {
        if is_library_browse_id(id) {
            return None;
        }
    }

    let page_type = endpoint.and_then(browse_page_type);
    let subtitle = subtitle_text(renderer.get("subtitle"));
    let playlist_id = find_playlist_id(renderer);
    let thumbnail_url = music_thumbnail(renderer);
    let item_type = derive_item_type(
        browse_id.as_deref(),
        page_type.as_deref(),
        video_id.as_deref(),
    );
    Some(BrowseItem {
        title,
        subtitle,
        browse_id,
        params,
        video_id,
        playlist_id,
        thumbnail_url,
        item_type,
    })
}

/// The item endpoint: `navigationEndpoint`, then `onTap`, then
/// `playNavigationEndpoint` (port of `parseTwoRowItem`'s endpoint chain).
fn item_endpoint(item: &Value) -> Option<&Value> {
    ["navigationEndpoint", "onTap", "playNavigationEndpoint"]
        .iter()
        .find_map(|key| item.get(*key))
        .filter(|endpoint| endpoint.is_object())
}

/// The `browseEndpoint` object of an endpoint, when present.
fn browse_endpoint(endpoint: &Value) -> Option<&Value> {
    endpoint
        .get("browseEndpoint")
        .filter(|browse| browse.is_object())
}

/// Port of `YouTubeResponseParser.browseId`.
fn browse_id_of(endpoint: &Value) -> Option<String> {
    browse_endpoint(endpoint)?
        .get("browseId")
        .and_then(primitive_text)
}

/// Port of `YouTubeResponseParser.browsePageType`.
fn browse_page_type(endpoint: &Value) -> Option<String> {
    browse_endpoint(endpoint)?
        .get("browseEndpointContextSupportedConfigs")?
        .get("browseEndpointContextMusicConfig")?
        .get("pageType")
        .and_then(primitive_text)
}

/// Port of `YouTubeItemParser.watchEndpoint`: the direct `watchEndpoint`
/// object, then a recursive search through the command wrapper keys.
fn watch_endpoint(endpoint: &Value) -> Option<&Value> {
    if let Some(watch) = endpoint
        .get("watchEndpoint")
        .filter(|watch| watch.is_object())
    {
        return Some(watch);
    }
    [
        "innertubeCommand",
        "playNavigationEndpoint",
        "navigationEndpoint",
        "command",
    ]
    .iter()
    .find_map(|key| endpoint.get(*key).and_then(watch_endpoint))
}

/// Port of the original's `browseItem` when-clause (with
/// `parseTwoRowItem`'s video-id precedence). Page-type checks use `contains`
/// like `YouTubeItemParser`'s private helpers.
fn derive_item_type(
    browse_id: Option<&str>,
    page_type: Option<&str>,
    video_id: Option<&str>,
) -> BrowseItemType {
    if video_id.is_some() {
        // The original also detects podcast episodes via renderer flags; that
        // detection is not ported (see the module docs).
        return BrowseItemType::Song;
    }
    let browse_id = browse_id.unwrap_or("");
    let page_type = page_type.unwrap_or("");
    if browse_id.starts_with("MPED")
        || page_type == "MUSIC_PAGE_TYPE_NON_MUSIC_AUDIO_TRACK_PAGE"
        || page_type.contains("PODCAST_EPISODE")
    {
        BrowseItemType::Episode
    } else if page_type.contains("PODCAST") || browse_id.starts_with("MPSP") {
        BrowseItemType::Podcast
    } else if page_type.contains("ARTIST")
        || page_type.contains("USER_CHANNEL")
        || browse_id.starts_with("UC")
    {
        BrowseItemType::Artist
    } else if page_type.contains("ALBUM")
        || browse_id.starts_with("MPREb")
        || browse_id.contains("release_detail")
    {
        BrowseItemType::Album
    } else if page_type.contains("PLAYLIST") || is_playlist_browse_id(browse_id) {
        BrowseItemType::Playlist
    } else {
        BrowseItemType::Other
    }
}

/// Port of `YouTubeItemParser.isPlaylistBrowseId`.
fn is_playlist_browse_id(browse_id: &str) -> bool {
    browse_id.starts_with("FEmusic_library_")
        || browse_id.starts_with("VL")
        || browse_id.starts_with("PL")
        || browse_id.starts_with("RD")
        || browse_id.starts_with("LM:")
}

/// Port of `YouTubeItemParser.firstRunText` plus `parseTwoRowItem`'s
/// primitive fallback: the first run text, then `simpleText`, then a
/// primitive title.
fn first_run_text(value: Option<&Value>) -> Option<String> {
    let value = value?;
    if let Some(text) = value
        .get("runs")
        .and_then(Value::as_array)
        .and_then(|runs| runs.first())
        .and_then(|run| run.get("text"))
        .and_then(primitive_text)
    {
        return Some(text);
    }
    value
        .get("simpleText")
        .and_then(primitive_text)
        .or_else(|| primitive_text(value))
}

/// Port of `YouTubeItemParser.subtitleText` (without its non-breaking-space
/// normalization, see the module docs): the joined run texts, trimmed.
fn subtitle_text(value: Option<&Value>) -> Option<String> {
    let runs = value?.get("runs")?.as_array()?;
    let joined: String = runs
        .iter()
        .map(|run| run.get("text").and_then(primitive_text).unwrap_or_default())
        .collect();
    let trimmed = joined.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Finds the playable playlist id of a carousel item: the item endpoint's
/// `watchPlaylistEndpoint`, then the first one anywhere in the item menu.
/// Addition over the original (see the module docs).
fn find_playlist_id(renderer: &Value) -> Option<String> {
    if let Some(id) = item_endpoint(renderer)
        .and_then(|endpoint| endpoint.get("watchPlaylistEndpoint"))
        .and_then(|watch| watch.get("playlistId"))
        .and_then(primitive_text)
    {
        return Some(id);
    }
    let menu = renderer.get("menu")?.as_object()?;
    find_first_object(menu, "watchPlaylistEndpoint")?
        .get("playlistId")
        .and_then(primitive_text)
}

/// Port of `YouTubeItemParser.musicThumbnail`: the largest thumbnail of
/// `thumbnailRenderer`/`thumbnail` -> `musicThumbnailRenderer`, with the size
/// suffix swapped to `s0`.
fn music_thumbnail(renderer: &Value) -> Option<String> {
    let container = renderer
        .get("thumbnailRenderer")
        .or_else(|| renderer.get("thumbnail"))?;
    let thumbnails = container
        .get("musicThumbnailRenderer")?
        .get("thumbnail")?
        .get("thumbnails")?
        .as_array()?;
    // Port of `largestThumbnailUrl`: the largest by width*height (later
    // equal-size thumbnails win, like the original's `>=`).
    let mut best_url: Option<String> = None;
    let mut best_size: i64 = -1;
    for thumbnail in thumbnails {
        let Some(url) = thumbnail.get("url").and_then(primitive_text) else {
            continue;
        };
        let width = thumbnail.get("width").and_then(Value::as_i64).unwrap_or(0);
        let height = thumbnail.get("height").and_then(Value::as_i64).unwrap_or(0);
        let size = if width > 0 && height > 0 {
            width * height
        } else {
            width.max(height)
        };
        if size >= best_size {
            best_url = Some(url);
            best_size = size;
        }
    }
    best_url.map(|url| with_thumbnail_size(&url, "s0"))
}

/// Port of `withThumbnailSize`: swaps the `=w<digits>-h<digits>...` suffix
/// the original's regex (`=w\d+-h\d+.*$`) matches for `=<size>`.
fn with_thumbnail_size(url: &str, size: &str) -> String {
    let bytes = url.as_bytes();
    let mut index = 0;
    while index + 1 < bytes.len() {
        if bytes[index] == b'=' && bytes[index + 1] == b'w' {
            let mut cursor = index + 2;
            let width_start = cursor;
            while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
                cursor += 1;
            }
            if cursor > width_start
                && cursor + 1 < bytes.len()
                && bytes[cursor] == b'-'
                && bytes[cursor + 1] == b'h'
            {
                let mut height_cursor = cursor + 2;
                let height_start = height_cursor;
                while height_cursor < bytes.len() && bytes[height_cursor].is_ascii_digit() {
                    height_cursor += 1;
                }
                if height_cursor > height_start {
                    // All match positions are ASCII, so the slice is on a
                    // char boundary.
                    return format!("{}={}", &url[..index], size);
                }
            }
        }
        index += 1;
    }
    url.to_string()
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Reads an anonymous capture of the crate's own fixtures.
    fn fixture(name: &str) -> String {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/");
        std::fs::read_to_string(format!("{dir}{name}"))
            .unwrap_or_else(|error| panic!("failed to read fixture {name}: {error}"))
    }

    /// Builds a minimal home response around the given section elements.
    fn home_response(sections: Vec<Value>) -> String {
        json!({
            "contents": {
                "singleColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "selected": true,
                            "content": { "sectionListRenderer": { "contents": sections } }
                        }
                    }]
                }
            }
        })
        .to_string()
    }

    /// A minimal `musicTwoRowItemRenderer` with a browse endpoint.
    fn two_row_item(title: &str, browse_id: &str) -> Value {
        json!({
            "musicTwoRowItemRenderer": {
                "title": { "runs": [{ "text": title }] },
                "navigationEndpoint": { "browseEndpoint": { "browseId": browse_id } }
            }
        })
    }

    /// A minimal carousel shelf; `shelf_browse_id` becomes the header's
    /// more-content button endpoint when set.
    fn carousel_shelf(title: &str, shelf_browse_id: Option<&str>, items: Vec<Value>) -> Value {
        let mut header = json!({
            "musicCarouselShelfBasicHeaderRenderer": {
                "title": { "runs": [{ "text": title }] }
            }
        });
        if let Some(id) = shelf_browse_id {
            header["musicCarouselShelfBasicHeaderRenderer"]["moreContentButton"] = json!({
                "buttonRenderer": {
                    "navigationEndpoint": { "browseEndpoint": { "browseId": id } }
                }
            });
        }
        json!({
            "musicCarouselShelfRenderer": {
                "header": header,
                "contents": items
            }
        })
    }

    #[test]
    fn parses_fixture_shelves() {
        let shelves = parse_home_shelves(&fixture("browse-home.json")).unwrap();
        assert_eq!(shelves.len(), 3);
        assert_eq!(shelves[0].title, "Party music");
        assert_eq!(shelves[1].title, "All hits");
        assert_eq!(shelves[2].title, "The sound of autumn");
        assert_eq!(
            shelves[0].subtitle.as_deref(),
            Some("IT'S THAT TIME OF THE WEEK")
        );
        assert_eq!(
            shelves[1].subtitle.as_deref(),
            Some("THE BIGGEST HITS OF ALL TIMES!")
        );
        assert_eq!(shelves[2].subtitle.as_deref(), Some("SWEATER WEATHER"));
        // The fixture carousels carry no more-content endpoint.
        assert_eq!(shelves[0].browse_id, None);
        assert_eq!(shelves[0].params, None);
    }

    #[test]
    fn parses_fixture_item_counts() {
        let shelves = parse_home_shelves(&fixture("browse-home.json")).unwrap();
        assert_eq!(shelves[0].items.len(), 10);
        assert_eq!(shelves[1].items.len(), 9);
        assert_eq!(shelves[2].items.len(), 9);
        let total: usize = shelves.iter().map(|shelf| shelf.items.len()).sum();
        assert_eq!(total, 28);
    }

    #[test]
    fn parses_fixture_first_item_fields() {
        let shelves = parse_home_shelves(&fixture("browse-home.json")).unwrap();
        let item = &shelves[0].items[0];
        assert_eq!(item.title, "Hip-Hop Classics");
        assert_eq!(
            item.subtitle.as_deref(),
            Some("The Notorious B.I.G., JAŸ-Z, Dr. Dre, Eminem")
        );
        assert_eq!(
            item.browse_id.as_deref(),
            Some("VLRDCLAK5uy_kP2172rQNb3KFXz880xp6M98R_ME5CIKA")
        );
        assert_eq!(item.params.as_deref(), Some("ggMEgAKPAw%3D%3D"));
        assert_eq!(item.video_id, None);
        assert_eq!(
            item.playlist_id.as_deref(),
            Some("RDCLAK5uy_kP2172rQNb3KFXz880xp6M98R_ME5CIKA")
        );
        assert_eq!(item.item_type, BrowseItemType::Playlist);
        assert_eq!(
            item.thumbnail_url.as_deref(),
            Some(
                "https://yt3.googleusercontent.com/QbaOnF8DHmwx70wCX4E3e8QcmkZNaO91jkIqz1U-UcW_PFYzA2419D7icVlUZRrWwsDqxAal_RzCOg=s0"
            )
        );
    }

    #[test]
    fn parses_fixture_item_types_and_spot_checks() {
        let shelves = parse_home_shelves(&fixture("browse-home.json")).unwrap();
        for shelf in &shelves {
            for item in &shelf.items {
                assert_eq!(item.item_type, BrowseItemType::Playlist);
                assert!(item
                    .browse_id
                    .as_deref()
                    .map(|id| id.starts_with("VLRDCLAK5uy_"))
                    .unwrap_or(false));
                assert_eq!(item.video_id, None);
            }
        }
        // Spot checks verified against the fixture with python3.
        let item = &shelves[2].items[1];
        assert_eq!(item.title, "Soft Rock Ballads");
        assert_eq!(
            item.subtitle.as_deref(),
            Some("Eagles, Fleetwood Mac, Air Supply, Whitesnake")
        );
        assert_eq!(
            item.browse_id.as_deref(),
            Some("VLRDCLAK5uy_nyKVppE-RpLkeCcwLct4rvN9e8AAsS_qw")
        );
        // Titles are not trimmed (port of the original's firstRunText).
        assert_eq!(shelves[2].items[3].title, "mindful ");
    }

    #[test]
    fn filters_library_shelves() {
        // A library shelf with an otherwise valid item must be dropped whole,
        // while a personal recommendation shelf stays.
        let library_shelf = carousel_shelf(
            "Last played",
            Some("FEmusic_library_recent_activity"),
            vec![two_row_item(
                "Liked songs",
                "FEmusic_library_liked_playlists",
            )],
        );
        let personal_shelf = carousel_shelf(
            "Your mixes",
            None,
            vec![two_row_item("My Supermix", "VLRDCLAK5uy_personal0")],
        );
        let json = home_response(vec![library_shelf, personal_shelf]);
        let shelves = parse_home_shelves(&json).unwrap();
        assert_eq!(shelves.len(), 1);
        assert_eq!(shelves[0].title, "Your mixes");
        assert_eq!(shelves[0].items.len(), 1);
        assert_eq!(shelves[0].items[0].title, "My Supermix");
    }

    #[test]
    fn filters_library_items() {
        // A mixed shelf keeps only its non-library items...
        let mixed_shelf = carousel_shelf(
            "Mixed",
            None,
            vec![
                two_row_item(
                    "Library playlist",
                    "FEmusic_library_privately_owned_playlists",
                ),
                two_row_item("Editorial playlist", "VLRDCLAK5uy_editorial0"),
            ],
        );
        // ...and a shelf whose only item is a library item is dropped like
        // any other empty shelf.
        let only_library_shelf = carousel_shelf(
            "Only library",
            None,
            vec![two_row_item(
                "Library playlist",
                "FEmusic_library_privately_owned_playlists",
            )],
        );
        let json = home_response(vec![mixed_shelf, only_library_shelf]);
        let shelves = parse_home_shelves(&json).unwrap();
        assert_eq!(shelves.len(), 1);
        assert_eq!(shelves[0].title, "Mixed");
        assert_eq!(shelves[0].items.len(), 1);
        assert_eq!(shelves[0].items[0].title, "Editorial playlist");
    }

    #[test]
    fn derives_item_types_from_page_type_and_browse_id() {
        let song_item = json!({
            "musicTwoRowItemRenderer": {
                "title": { "runs": [{ "text": "Song" }] },
                "navigationEndpoint": { "watchEndpoint": { "videoId": "dQw4w9WgXcQ" } }
            }
        });
        let page_type_item = json!({
            "musicTwoRowItemRenderer": {
                "title": { "runs": [{ "text": "Pl" }] },
                "navigationEndpoint": {
                    "browseEndpoint": {
                        "browseId": "FEmusic_xyz",
                        "browseEndpointContextSupportedConfigs": {
                            "browseEndpointContextMusicConfig": {
                                "pageType": "MUSIC_PAGE_TYPE_PLAYLIST"
                            }
                        }
                    }
                }
            }
        });
        let cases: Vec<(Value, BrowseItemType)> = vec![
            (song_item, BrowseItemType::Song),
            (
                two_row_item("Episode", "MPEDabc123"),
                BrowseItemType::Episode,
            ),
            (
                two_row_item("Podcast", "MPSPabc123"),
                BrowseItemType::Podcast,
            ),
            (two_row_item("Artist", "UCabc123"), BrowseItemType::Artist),
            (two_row_item("Album", "MPREbabc123"), BrowseItemType::Album),
            (
                two_row_item("Moods", "FEmusic_moods_and_genres"),
                BrowseItemType::Other,
            ),
            // Page-type-driven derivation with a neutral browse id.
            (page_type_item, BrowseItemType::Playlist),
        ];
        for (item, expected) in cases {
            let json = home_response(vec![carousel_shelf("Shelf", None, vec![item])]);
            let shelves = parse_home_shelves(&json).unwrap();
            assert_eq!(shelves.len(), 1);
            assert_eq!(shelves[0].items[0].item_type, expected);
        }
    }

    #[test]
    fn rejects_invalid_json() {
        assert!(matches!(
            parse_home_shelves("this is not json"),
            Err(ParseError::InvalidJson(_))
        ));
    }

    #[test]
    fn returns_empty_for_response_without_shelves() {
        assert_eq!(parse_home_shelves("{}"), Ok(vec![]));
        // A section list without contents is not an error either.
        assert_eq!(parse_home_shelves(&home_response(vec![])), Ok(vec![]));
        // Items without any id are dropped like the original's mapNotNull.
        let no_id_item = json!({
            "musicTwoRowItemRenderer": {
                "title": { "runs": [{ "text": "No id" }] }
            }
        });
        let json = home_response(vec![carousel_shelf("Shelf", None, vec![no_id_item])]);
        assert_eq!(parse_home_shelves(&json), Ok(vec![]));
    }
}
