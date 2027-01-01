//! Innertube search-response parser, ported from the Kotlin original.
//!
//! [`parse_search_results`] reads an anonymous WEB_REMIX search response
//! (`contents.tabbedSearchResultsRenderer` -> tabs -> `sectionListRenderer`)
//! and mirrors:
//! * the section walk of `YouTubeSearchParser.parseSearchResponse`
//!   (`YouTubeSearchParser.kt`): the `musicCardShelfRenderer` top-result card
//!   (via `parseCardShelfItem`, including its `withoutCardTypeLabel` subtitle
//!   cleanup), `musicShelfRenderer` shelves and `itemSectionRenderer` rows,
//!   in document order (card item first, then its contents, then the rows).
//! * the item mapping of `YouTubeItemParser.parseItem` (`YouTubeItemParser.kt`)
//!   for the renderer shapes anonymous search returns: the flex-column
//!   `musicResponsiveListItemRenderer` rows, the two-row shape the card shelf
//!   is turned into, and navigation-button/category browse items.
//! * the metadata classification of `YouTubeItemParser.extractMetadata`
//!   (artists, durations, play counts, row-type labels) and the browse-item
//!   typing of `YouTubeItemParser.browseItem` (episode/podcast/artist/album/
//!   playlist/browse from the page type and the browse-id prefixes).
//! * the helpers of `YouTubeResponseParser.kt` (`searchSections`,
//!   `tabSectionList`, the text readers), `YouTubeMetadataParsing.kt`
//!   (`parseDurationSeconds`), `YouTubeJsonFlags.kt` (the podcast-episode
//!   flag) and `VideoType.kt` (`parseMusicVideoType`/`isVideoType`).
//!
//! Verified against the anonymous capture `fixtures/search-daft-punk.json`
//! (query "Daft Punk": 33 items — 8 songs, 3 videos, 3 albums, 6 playlists,
//! 7 artists, 3 episodes, 3 podcasts).
//!
//! Documented deviations from the original:
//! * The original maps items to its `YTItem` hierarchy (`SongItem`,
//!   `ArtistItem`, ...); the port flattens them into [`SearchResultItem`]
//!   with a [`SearchResultKind`]. Not ported fields: thumbnails, album links
//!   (`AlbumTiny`), podcast ids, `playlistSetVideoId`, the
//!   explicit/new-release/editable renderer flags, the grey-out
//!   availability check, playback progress and the episode played-state
//!   menus.
//! * Songs and videos are both `SongItem`s in the original, distinguished via
//!   `musicVideoType` (`isVideoSong`); the port surfaces the distinction as
//!   [`SearchResultKind::Song`] vs [`SearchResultKind::Video`] using the same
//!   `VideoType.kt` marker order. The live-badge check and the title-regex
//!   inference of `resolveParsedMusicVideoType` are not ported; a playable
//!   row without any `musicVideoType` value defaults to `Song`.
//! * Row-type labels: the original's metadata collector only recognizes
//!   song/video/album/single/ep/playlist as type labels, so labels like
//!   "Artist", "Episode", "Podcast" or "Profile" fall into its unlinked-name
//!   pool and can become fallback artist names (an artist row's fallback
//!   artist is the literal word "Artist" in the original, invisible inside
//!   its `ArtistItem`). The port recognizes the extended label set, keeps the
//!   raw label in [`SearchResultItem::type_label`] and never lets a label
//!   become an artist name. Profile rows map to [`SearchResultKind::Artist`]
//!   like the original's `browseItem` (USER_CHANNEL page type), with the
//!   label preserved in `type_label`.
//! * Fallback artists: the port keeps the original's fallback (the first
//!   unlinked name becomes an artist without id when no linked artist
//!   exists) but drops the ambiguous-links machinery. Linked runs matching no
//!   known type contribute only their text to the name pool, and podcast-show
//!   links (MPSP id or podcast page type) are skipped entirely instead of
//!   feeding the original's last-resort fallbacks.
//! * Years: pure year runs are skipped by the metadata collector like in the
//!   original (its `isPodcastDateText` includes the year regex) and surfaced
//!   through a separate `extractYear` pass over the browse-item subtitle runs,
//!   like the original. Inside [`classify`], date-shaped and year-shaped
//!   split parts carry the same guards (the original's `classify` has none).
//! * `play_count_text` is the raw metadata count text; the original's
//!   `collectionCountText` (playlist/album track counts) and
//!   `parseDisplayCount` are not ported. The digit-prefixed count rule
//!   additionally requires an alphabetic character so pure numbers never
//!   become play counts.
//! * `parseDurationSeconds` is ported exactly (colon/dot separated, 2-3
//!   parts, trailing parts exactly two digits, at most 59). The text-duration
//!   parser of the original's episode-stat helper ("3 min 42 s") is not
//!   ported.
//! * Not ported, as out of scope for anonymous search parsing: continuations
//!   and continuation shelves, filter chips, carousel/playlist shelf
//!   sections, multi-row items (`musicMultiRowListItemRenderer` and the
//!   onTap/playbackProgress triggers), uploaded/private-song renderers, and
//!   the operation-level features of `YouTubeSearchOperations.kt`
//!   (top-result album lookup, card-artist completion for top-result songs,
//!   blocked-content filtering, search history, suggestions, summary
//!   grouping, episode filtering) plus everything authenticated.
//! * The shared [`ParseError`] is reused from [`crate::parse`].
//!   [`ParseError::MissingHeader`] signals a response without a readable
//!   search section list (missing `contents`, or neither
//!   `tabbedSearchResultsRenderer` nor `sectionListRenderer`); the shared
//!   variant's display text mentions `musicResponsiveHeaderRenderer`, the
//!   same reuse pattern as [`crate::parse_album`]. An existing but empty
//!   section list parses as empty results, like the original's empty list.
//!   [`ParseError::MissingTitle`] is unused.
//! * Malformed JSON types where kotlinx.serialization's throwing accessors
//!   (`.jsonObject`/`.jsonArray`) would abort the whole item in the original
//!   are treated as absent instead (crate convention, see
//!   [`crate::parse_artist`]).
//! * The podcast-date and localized-count regexes are hand-ported without a
//!   regex dependency: `\d` maps to ASCII digits (the JVM default), `\s` and
//!   `\p{N}` are approximated with `char::is_whitespace`/`char::is_numeric`.
//! * Button-style titles use the shared `runText` helper (simpleText, joined
//!   runs, text primitive); the original's item-parser-local `runText` reads
//!   joined runs only.

use serde_json::{Map, Value};

use crate::parse::ParseError;

/// The parsed results of an Innertube search response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResults {
    /// The result items in document order: the top-result card item first,
    /// then its shelf contents, then the section rows (like the original's
    /// `parseSearchResponse`).
    pub items: Vec<SearchResultItem>,
}

/// One search result item, flattened from the original's `YTItem` hierarchy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResultItem {
    /// Item title (the first flex-column run text, or the two-row title).
    pub title: String,
    /// Artists named by the item's metadata runs, in run order. Linked runs
    /// carry their browse id; the fallback artist (first unlinked name when
    /// nothing is linked) has no id.
    pub artists: Vec<SearchArtist>,
    /// The result type derived from the renderer fields (see the module docs
    /// for the derivation and the deviations).
    pub kind: SearchResultKind,
    /// Watch video id for playable items (songs, videos, episodes); `None`
    /// for browse items. For browse-typed episodes it carries the browse id
    /// without the `MPED` prefix, like the original's `EpisodeItem.id`.
    pub video_id: Option<String>,
    /// Browse id of the item's navigation endpoint when it has one.
    pub browse_id: Option<String>,
    /// Duration in seconds when a metadata run or fixed column carries one.
    pub duration_seconds: Option<u64>,
    /// Raw play/view/audience count text (for example `"870M plays"`).
    pub play_count_text: Option<String>,
    /// Four-digit year text of browse items (albums), from the separate
    /// year pass like the original's `extractYear`.
    pub year: Option<String>,
    /// Raw row-type label run ("Song", "Video", "Album", "Artist",
    /// "Playlist", "Episode", "Podcast", "Profile", ...).
    pub type_label: Option<String>,
}

/// An artist named by a result item's metadata runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchArtist {
    /// Artist name (the run text).
    pub name: String,
    /// Browse id of the run's browse endpoint when the run is linked.
    pub browse_id: Option<String>,
}

/// The result type derived from the renderer fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchResultKind {
    /// Playable audio track (music video type ATV or none).
    Song,
    /// Playable video (music video type OMV/UGC/VIDEO/LIVE).
    Video,
    /// Artist or profile row (artist/USER_CHANNEL page type or `UC` id).
    Artist,
    /// Album row (album page type or `MPREb`/`release_detail` id).
    Album,
    /// Playlist row (playlist page type or `VL`/`PL`/`RD`/`LM:` id).
    Playlist,
    /// Podcast episode (`MPED` id, non-music-audio-track page type or the
    /// podcast-episode renderer flag).
    Episode,
    /// Podcast show (podcast page type or `MPSP` id).
    Podcast,
    /// Anything else with a browse id (the original's `BrowseItem`).
    Browse,
}

/// Parses the result items out of an Innertube search response body.
///
/// Mirrors `YouTubeSearchParser.parseSearchResponse` with the item mapping
/// of `YouTubeItemParser.parseItem` (see the module docs for the ported
/// semantics and the deviations). Items that match no known renderer shape
/// are skipped like the original's `parseItem` returning null.
///
/// # Errors
///
/// Returns [`ParseError::InvalidJson`] when the body is not valid JSON and
/// [`ParseError::MissingHeader`] when the response carries no readable
/// search section list (see the module docs for the reused variant).
pub fn parse_search_results(json: &str) -> Result<SearchResults, ParseError> {
    let root: Value =
        serde_json::from_str(json).map_err(|error| ParseError::InvalidJson(error.to_string()))?;
    let sections = search_sections(&root).ok_or(ParseError::MissingHeader)?;
    let mut items = Vec::new();
    for section in sections {
        let Some(section_obj) = section.as_object() else {
            continue;
        };
        if let Some(card_shelf) = section_obj
            .get("musicCardShelfRenderer")
            .filter(|value| value.is_object())
        {
            if let Some(card_item) = parse_card_shelf_item(card_shelf) {
                items.push(card_item);
            }
            if let Some(contents) = get(Some(card_shelf), "contents").and_then(Value::as_array) {
                for content in contents {
                    if let Some(item) = parse_item(content) {
                        items.push(item);
                    }
                }
            }
            continue;
        }
        if let Some(shelf) = section_obj
            .get("musicShelfRenderer")
            .filter(|value| value.is_object())
        {
            if let Some(contents) = get(Some(shelf), "contents").and_then(Value::as_array) {
                for content in contents {
                    if let Some(item) = parse_item(content) {
                        items.push(item);
                    }
                }
            }
            continue;
        }
        if let Some(item_section) = section_obj
            .get("itemSectionRenderer")
            .filter(|value| value.is_object())
        {
            if let Some(contents) = get(Some(item_section), "contents").and_then(Value::as_array) {
                for content in contents {
                    let target = get(Some(content), "musicResponsiveListItemRenderer")
                        .filter(|value| value.is_object())
                        .or_else(|| {
                            get(Some(content), "musicTwoRowItemRenderer")
                                .filter(|value| value.is_object())
                        })
                        .or_else(|| {
                            get(Some(content), "musicNavigationButtonRenderer")
                                .filter(|value| value.is_object())
                        })
                        .unwrap_or(content);
                    if let Some(item) = parse_item(target) {
                        items.push(item);
                    }
                }
            }
        }
    }
    Ok(SearchResults { items })
}

/// Row-type labels recognized by the metadata classification. Extended
/// beyond the original's set (see the module docs).
const TYPE_LABELS: [&str; 10] = [
    "song", "video", "album", "single", "ep", "playlist", "artist", "episode", "podcast", "profile",
];

/// Metadata collected from a row's text runs (port of the original's
/// `MetadataCollector` result, minus the unported album/podcast fields).
#[derive(Default)]
struct Metadata {
    artists: Vec<SearchArtist>,
    names: Vec<String>,
    duration_seconds: Option<u64>,
    play_count_text: Option<String>,
    type_label: Option<String>,
    year: Option<String>,
}

/// Object access helper: `get(value, key)` on an optional value.
fn get<'a>(value: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    value?.as_object()?.get(key)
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
fn run_text(value: Option<&Value>) -> Option<String> {
    let obj = value?.as_object()?;
    if let Some(simple) = obj.get("simpleText").and_then(primitive_text) {
        return Some(simple);
    }
    if let Some(runs) = obj.get("runs").and_then(Value::as_array) {
        let joined: String = runs
            .iter()
            .map(|run| {
                get(Some(run), "text")
                    .and_then(primitive_text)
                    .unwrap_or_default()
            })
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
        .or_else(|| run_text(value))
        .or_else(|| get(value, "content").and_then(primitive_text))
}

/// Port of `YouTubeItemParser.firstRunText`: the first run's text, then
/// `simpleText`.
fn first_run_text(value: Option<&Value>) -> Option<String> {
    let obj = value?.as_object()?;
    if let Some(runs) = obj.get("runs").and_then(Value::as_array) {
        if let Some(text) = runs
            .first()
            .and_then(|run| get(Some(run), "text"))
            .and_then(primitive_text)
        {
            return Some(text);
        }
    }
    obj.get("simpleText").and_then(primitive_text)
}

/// Port of `YouTubeResponseParser.browseId` on an endpoint object.
fn browse_id_of(endpoint: Option<&Value>) -> Option<String> {
    get(get(endpoint, "browseEndpoint"), "browseId").and_then(primitive_text)
}

/// Port of `YouTubeResponseParser.browsePageType` on an endpoint object.
fn page_type_of(endpoint: Option<&Value>) -> Option<String> {
    let configs = get(
        get(endpoint, "browseEndpoint"),
        "browseEndpointContextSupportedConfigs",
    );
    let music = get(configs, "browseEndpointContextMusicConfig");
    get(music, "pageType").and_then(primitive_text)
}

/// Port of `YouTubeItemParser.watchEndpoint`: the `watchEndpoint` entry,
/// then the nested command keys.
fn watch_endpoint(value: Option<&Value>) -> Option<&Value> {
    let obj = value?.as_object()?;
    if let Some(endpoint) = obj.get("watchEndpoint").filter(|value| value.is_object()) {
        return Some(endpoint);
    }
    [
        "innertubeCommand",
        "playNavigationEndpoint",
        "navigationEndpoint",
        "command",
    ]
    .iter()
    .find_map(|key| watch_endpoint(obj.get(*key)))
}

/// Port of `YouTubeResponseParser.findFirstObject`: the direct `key` entry
/// first, then a depth-first search over object values and array items.
fn find_first_object<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(obj) = value.as_object() {
        if let Some(found) = obj.get(key).filter(|value| value.is_object()) {
            return Some(found);
        }
        for nested in obj.values() {
            if let Some(found) = find_first_object(nested, key) {
                return Some(found);
            }
        }
    } else if let Some(items) = value.as_array() {
        for item in items {
            if let Some(found) = find_first_object(item, key) {
                return Some(found);
            }
        }
    }
    None
}

/// Port of `YouTubeExplicitBadge.findStringValue`: the direct `key` string
/// first, then a depth-first search over values and items.
fn find_string_value<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    match value {
        Value::Object(obj) => {
            if let Some(Value::String(text)) = obj.get(key) {
                return Some(text);
            }
            obj.values()
                .find_map(|nested| find_string_value(nested, key))
        }
        Value::Array(items) => items.iter().find_map(|item| find_string_value(item, key)),
        _ => None,
    }
}

/// Port of `YouTubeJsonFlags.anyJsonText`: inspects both keys and values.
fn any_json_text(value: &Value, predicate: &impl Fn(&str) -> bool) -> bool {
    match value {
        Value::Object(obj) => obj
            .iter()
            .any(|(key, nested)| predicate(key) || any_json_text(nested, predicate)),
        Value::Array(items) => items.iter().any(|item| any_json_text(item, predicate)),
        Value::String(text) => predicate(text),
        _ => false,
    }
}

/// Whether a browse id names an album, like the original's
/// `isAlbumBrowseId`.
fn is_album_browse_id(id: &str) -> bool {
    id.starts_with("MPREb")
        || id.contains("release_detail")
        || id.starts_with("FEmusic_release_detail")
}

/// Whether a browse id names a playlist, like the original's
/// `isPlaylistBrowseId`.
fn is_playlist_browse_id(id: &str) -> bool {
    ["FEmusic_library_", "VL", "PL", "RD", "LM:"]
        .iter()
        .any(|prefix| id.starts_with(prefix))
}

/// Port of `YouTubeMetadataParsing.parseDurationSeconds`: colon/dot
/// separated parts, 2-3 of them, trailing parts exactly two digits and at
/// most 59 (some locales format durations as 3.42 instead of 3:42).
fn parse_duration_seconds(text: &str) -> Option<u64> {
    let normalized = text.trim().replace('.', ":");
    let parts: Vec<&str> = normalized.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    if parts[1..].iter().any(|part| part.len() != 2) {
        return None;
    }
    let mut values: Vec<u64> = Vec::with_capacity(parts.len());
    for part in &parts {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        values.push(part.parse().ok()?);
    }
    if values[1..].iter().any(|value| *value > 59) {
        return None;
    }
    Some(values.iter().fold(0u64, |total, value| total * 60 + value))
}

/// Hand port of the original's `isPodcastDateText`: the podcast-date regex
/// (relative dates, month-name dates, numeric dates) or a pure year. `\d`
/// maps to ASCII digits like the JVM default.
fn is_podcast_date_text(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.len() == 4 && trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return true;
    }
    let collapsed = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = collapsed.to_lowercase();
    if matches!(lower.as_str(), "today" | "yesterday" | "just now") {
        return true;
    }
    // Relative dates: "3 days ago", "2 mo ago", "5h ago".
    if let Some(rest) = lower.strip_suffix(" ago") {
        let rest = rest.trim_end();
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            let unit = rest[digits.len()..].trim_start();
            const UNITS: [&str; 18] = [
                "minute", "minutes", "hour", "hours", "day", "days", "week", "weeks", "month",
                "months", "year", "years", "mo", "m", "s", "h", "d", "w",
            ];
            if UNITS.contains(&unit) || unit == "y" {
                return true;
            }
        }
    }
    // Month-name dates: "Feb 25, 2026", "Feb 25".
    if let Some((month, rest)) = lower.split_once(' ') {
        let month = month.strip_suffix('.').unwrap_or(month);
        const MONTHS: [&str; 24] = [
            "jan",
            "january",
            "feb",
            "february",
            "mar",
            "march",
            "apr",
            "april",
            "may",
            "jun",
            "june",
            "jul",
            "july",
            "aug",
            "august",
            "sep",
            "sept",
            "september",
            "oct",
            "october",
            "nov",
            "november",
            "dec",
            "december",
        ];
        if MONTHS.contains(&month) {
            let rest = rest.trim();
            let (day, year) = match rest.split_once(',') {
                Some((day, year)) => (day.trim(), Some(year.trim())),
                None => (rest, None),
            };
            let day_ok =
                !day.is_empty() && day.len() <= 2 && day.bytes().all(|byte| byte.is_ascii_digit());
            let year_ok = year
                .map(|year| year.len() == 4 && year.bytes().all(|byte| byte.is_ascii_digit()))
                .unwrap_or(true);
            if day_ok && year_ok {
                return true;
            }
        }
    }
    // Numeric dates: "12/25/2026", "12-25-26".
    for separator in ['/', '-'] {
        let parts: Vec<&str> = collapsed.split(separator).collect();
        if parts.len() == 3
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
            && parts[0].len() <= 2
            && parts[1].len() <= 2
            && (parts[2].len() == 2 || parts[2].len() == 4)
        {
            return true;
        }
    }
    false
}

/// Port of `YouTubeResponseParser.isMetadataSeparator`, applied to the
/// already trimmed text.
fn is_metadata_separator(trimmed: &str) -> bool {
    trimmed.is_empty() || trimmed == "•" || trimmed == "&" || trimmed == ","
}

/// Hand port of the original's `localizedCountRegex`
/// (`^\p{N}+[.,]\p{N}+\s+.+`).
fn localized_count_shape(text: &str) -> bool {
    let mut chars = text.chars();
    if !chars.next().map(|c| c.is_numeric()).unwrap_or(false) {
        return false;
    }
    for c in chars.by_ref() {
        if !c.is_numeric() {
            if c != '.' && c != ',' {
                return false;
            }
            break;
        }
    }
    let mut seen_second_digits = false;
    for c in chars.by_ref() {
        if c.is_numeric() {
            seen_second_digits = true;
        } else {
            if !seen_second_digits || !c.is_whitespace() {
                return false;
            }
            // `.+`: at least one more character after the whitespace.
            return chars.next().is_some();
        }
    }
    false
}

/// Port of `VideoType.kt parseMusicVideoType`/`isVideoType`: whether the
/// raw music video type marks a video (OMV, UGC, VIDEO, LIVE), with the
/// original's marker order.
fn is_video_type(raw: Option<&str>) -> bool {
    let Some(raw) = raw else {
        return false;
    };
    let upper = raw.to_uppercase();
    let trimmed = upper.trim();
    let normalized = trimmed.strip_prefix("MUSIC_VIDEO_TYPE_").unwrap_or(trimmed);
    if ["OMV", "OFFICIAL_SOURCE_MUSIC_VIDEO", "OFFICIAL_SOURCE"]
        .iter()
        .any(|marker| normalized.contains(marker))
    {
        return true;
    }
    if ["UGC", "USER_GENERATED"]
        .iter()
        .any(|marker| normalized.contains(marker))
    {
        return true;
    }
    if normalized.contains("ATV") {
        return false;
    }
    if normalized.contains("PODCAST_EPISODE") || normalized.contains("PODCAST") {
        return false;
    }
    if normalized.contains("LIVE") {
        return true;
    }
    normalized == "VIDEO" || normalized == "VIDEOS" || normalized.contains("VIDEO")
}

/// Port of the podcast-episode renderer flag of `YouTubeJsonFlags`
/// (`rendererFlags().podcastEpisode`).
fn podcast_episode_flag(renderer: &Value) -> bool {
    any_json_text(renderer, &|text: &str| {
        text.contains("PODCAST_EPISODE") || text == "MUSIC_PAGE_TYPE_NON_MUSIC_AUDIO_TRACK_PAGE"
    })
}

/// Port of `YouTubeItemParser.fixedColumnDuration`.
fn fixed_column_duration(renderer: &Value) -> Option<u64> {
    let column = get(Some(renderer), "fixedColumns")?.as_array()?.first()?;
    let text = get(
        get(Some(column), "musicResponsiveListItemFixedColumnRenderer"),
        "text",
    );
    parse_duration_seconds(&text_content(text)?)
}

/// Port of `YouTubeItemParser.flexColumnRuns`.
fn flex_column_runs(column: Option<&Value>) -> Option<&Vec<Value>> {
    let renderer = get(column, "musicResponsiveListItemFlexColumnRenderer");
    get(get(renderer, "text"), "runs").and_then(Value::as_array)
}

/// Port of `YouTubeItemParser.extractYear`: the first run whose trimmed
/// text is exactly a four-digit year.
fn extract_year(runs: &[&Value]) -> Option<String> {
    runs.iter().find_map(|run| {
        let text = get(Some(run), "text").and_then(primitive_text)?;
        let trimmed = text.trim();
        (trimmed.len() == 4 && trimmed.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| trimmed.to_string())
    })
}

/// Port of `YouTubeItemParser.MetadataCollector.classify` for one text run
/// (see the module docs for the deviations).
fn classify(meta: &mut Metadata, text: &str, endpoint: Option<&Value>) {
    if text.trim().is_empty() {
        return;
    }
    if let Some(browse_id) = browse_id_of(endpoint) {
        let page_type = page_type_of(endpoint).unwrap_or_default();
        if page_type.contains("ALBUM") || is_album_browse_id(&browse_id) {
            // Album links are not surfaced (see the module docs).
            return;
        }
        if page_type.contains("ARTIST")
            || page_type.contains("USER_CHANNEL")
            || browse_id.starts_with("UC")
        {
            meta.artists.push(SearchArtist {
                name: text.to_string(),
                browse_id: Some(browse_id),
            });
            return;
        }
        if page_type.contains("PODCAST") || browse_id.starts_with("MPSP") {
            // Podcast-show links name the show, not an artist.
            return;
        }
        // Ambiguous link: keep the text only, like the original's
        // fallback name pool.
        meta.names.push(text.to_string());
        return;
    }
    let lower = text.to_lowercase();
    if is_podcast_date_text(text) {
        return;
    }
    if TYPE_LABELS.contains(&lower.as_str()) {
        meta.type_label = Some(text.to_string());
        return;
    }
    if ["views", "plays", "listeners", "audience"]
        .iter()
        .any(|word| lower.contains(word))
    {
        meta.play_count_text = Some(text.to_string());
        return;
    }
    if let Some(duration) = parse_duration_seconds(text) {
        meta.duration_seconds = Some(duration);
        return;
    }
    if text.len() == 4 && text.bytes().all(|byte| byte.is_ascii_digit()) {
        if meta.year.is_none() {
            meta.year = Some(text.to_string());
        }
        return;
    }
    if text.chars().next().map(|c| c.is_numeric()).unwrap_or(false)
        && text.chars().any(|c| c.is_alphabetic())
        && (!meta.artists.is_empty() || !meta.names.is_empty() || localized_count_shape(text))
    {
        meta.play_count_text = Some(text.to_string());
        return;
    }
    meta.names.push(text.to_string());
}

/// Port of `YouTubeItemParser.extractMetadata` over the given text runs.
fn extract_metadata(runs: &[&Value]) -> Metadata {
    let mut meta = Metadata::default();
    for run in runs {
        let text = get(Some(run), "text")
            .and_then(primitive_text)
            .unwrap_or_default()
            .trim()
            .to_string();
        if is_metadata_separator(&text) {
            continue;
        }
        let endpoint = get(Some(run), "navigationEndpoint").filter(|value| value.is_object());
        if browse_id_of(endpoint).is_none() && is_podcast_date_text(&text) {
            continue;
        }
        if browse_id_of(endpoint).is_none() && text.contains(" • ") {
            for part in text.split(" • ") {
                classify(&mut meta, part.trim(), None);
            }
        } else {
            classify(&mut meta, &text, endpoint);
        }
    }
    // The original's fallback: the first unlinked name becomes an artist
    // without id when nothing is linked.
    if meta.artists.is_empty() && !meta.names.is_empty() {
        meta.artists.push(SearchArtist {
            name: meta.names[0].clone(),
            browse_id: None,
        });
    }
    meta
}

/// Port of `YouTubeItemParser.browseItem`'s type chain (contains-based page
/// type checks, browse-id prefixes, in the original's order).
fn classify_browse(browse_id: &str, page_type: Option<&str>) -> SearchResultKind {
    let page_type = page_type.unwrap_or("");
    if browse_id.starts_with("MPED")
        || page_type == "MUSIC_PAGE_TYPE_NON_MUSIC_AUDIO_TRACK_PAGE"
        || page_type.contains("PODCAST_EPISODE")
    {
        return SearchResultKind::Episode;
    }
    if page_type.contains("PODCAST") || browse_id.starts_with("MPSP") {
        return SearchResultKind::Podcast;
    }
    if page_type.contains("ARTIST")
        || page_type.contains("USER_CHANNEL")
        || browse_id.starts_with("UC")
    {
        return SearchResultKind::Artist;
    }
    if page_type.contains("ALBUM") || is_album_browse_id(browse_id) {
        return SearchResultKind::Album;
    }
    if page_type.contains("PLAYLIST") || is_playlist_browse_id(browse_id) {
        return SearchResultKind::Playlist;
    }
    SearchResultKind::Browse
}

/// Builds the flattened result item from the parsed parts.
fn make_item(
    title: String,
    meta: Metadata,
    kind: SearchResultKind,
    video_id: Option<String>,
    browse_id: Option<String>,
) -> SearchResultItem {
    SearchResultItem {
        title,
        artists: meta.artists,
        kind,
        video_id,
        browse_id,
        duration_seconds: meta.duration_seconds,
        play_count_text: meta.play_count_text,
        year: meta.year,
        type_label: meta.type_label,
    }
}

/// The playable-item kind: podcast episodes first, then the music video
/// type, defaulting to a song (see the module docs).
fn playable_kind(renderer: &Value) -> SearchResultKind {
    if podcast_episode_flag(renderer) {
        SearchResultKind::Episode
    } else if is_video_type(find_string_value(renderer, "musicVideoType")) {
        SearchResultKind::Video
    } else {
        SearchResultKind::Song
    }
}

/// Port of `YouTubeItemParser.parseResponsiveItem` for
/// `musicResponsiveListItemRenderer` rows.
fn parse_responsive_item(renderer: &Value) -> Option<SearchResultItem> {
    let empty_columns: Vec<Value> = Vec::new();
    let flex_columns = get(Some(renderer), "flexColumns")
        .and_then(Value::as_array)
        .unwrap_or(&empty_columns);
    let title = match flex_columns.first().and_then(|column| {
        first_run_text(get(
            get(Some(column), "musicResponsiveListItemFlexColumnRenderer"),
            "text",
        ))
    }) {
        Some(title) => title,
        None => {
            if get(Some(renderer), "playlistItemData").is_some() {
                String::new()
            } else {
                return None;
            }
        }
    };
    let endpoint = get(Some(renderer), "navigationEndpoint")
        .filter(|value| value.is_object())
        .or_else(|| get(Some(renderer), "onTap").filter(|value| value.is_object()));
    let browse_id = browse_id_of(endpoint);
    let page_type = page_type_of(endpoint);
    let video_id = get(get(Some(renderer), "playlistItemData"), "videoId")
        .and_then(primitive_text)
        .or_else(|| {
            watch_endpoint(endpoint)
                .and_then(|endpoint| get(Some(endpoint), "videoId"))
                .and_then(primitive_text)
        })
        .or_else(|| {
            let overlay = get(Some(renderer), "overlay");
            let content = get(get(overlay, "musicItemThumbnailOverlayRenderer"), "content");
            let button = get(content, "musicPlayButtonRenderer");
            watch_endpoint(get(button, "playNavigationEndpoint"))
                .and_then(|endpoint| get(Some(endpoint), "videoId"))
                .and_then(primitive_text)
        })
        .or_else(|| {
            let first_run = flex_column_runs(flex_columns.first())?.first()?;
            watch_endpoint(get(Some(first_run), "navigationEndpoint"))
                .and_then(|endpoint| get(Some(endpoint), "videoId"))
                .and_then(primitive_text)
        });
    let is_album = browse_id.as_deref().is_some_and(|id| {
        page_type
            .as_deref()
            .is_some_and(|page_type| page_type.contains("ALBUM"))
            || is_album_browse_id(id)
    });
    if video_id.is_some() && !is_album {
        let mut meta_runs: Vec<&Value> = Vec::new();
        for column in flex_columns.iter().skip(1) {
            if let Some(runs) = flex_column_runs(Some(column)) {
                meta_runs.extend(runs.iter());
            }
        }
        let mut meta = extract_metadata(&meta_runs);
        if meta.duration_seconds.is_none() {
            meta.duration_seconds = fixed_column_duration(renderer);
        }
        return Some(make_item(
            title,
            meta,
            playable_kind(renderer),
            video_id,
            browse_id,
        ));
    }
    let browse_id = browse_id?;
    let subtitle_runs = get(get(Some(renderer), "subtitle"), "runs")
        .and_then(Value::as_array)
        .filter(|runs| !runs.is_empty())
        .or_else(|| {
            flex_columns
                .get(1)
                .and_then(|column| flex_column_runs(Some(column)))
        });
    let runs: Vec<&Value> = subtitle_runs.map_or(Vec::new(), |runs| runs.iter().collect());
    let mut meta = extract_metadata(&runs);
    meta.year = extract_year(&runs);
    let kind = classify_browse(&browse_id, page_type.as_deref());
    // The original's EpisodeItem id is the browse id without the MPED
    // prefix; other browse items keep no video id.
    let video_id = (kind == SearchResultKind::Episode).then(|| {
        browse_id
            .strip_prefix("MPED")
            .unwrap_or(&browse_id)
            .to_string()
    });
    Some(make_item(title, meta, kind, video_id, Some(browse_id)))
}

/// Port of `YouTubeItemParser.parseTwoRowItem` (the shape the card shelf is
/// turned into by `parseCardShelfItem`).
fn parse_two_row_item(renderer: &Value) -> Option<SearchResultItem> {
    let title = first_run_text(get(Some(renderer), "title"))
        .or_else(|| get(Some(renderer), "title").and_then(primitive_text))?;
    let endpoint = get(Some(renderer), "navigationEndpoint")
        .filter(|value| value.is_object())
        .or_else(|| get(Some(renderer), "onTap").filter(|value| value.is_object()))
        .or_else(|| {
            get(Some(renderer), "playNavigationEndpoint").filter(|value| value.is_object())
        });
    let browse_id = browse_id_of(endpoint);
    let page_type = page_type_of(endpoint);
    let video_id = watch_endpoint(endpoint)
        .and_then(|endpoint| get(Some(endpoint), "videoId"))
        .and_then(primitive_text);
    let runs: Vec<&Value> = get(get(Some(renderer), "subtitle"), "runs")
        .and_then(Value::as_array)
        .map_or(Vec::new(), |runs| runs.iter().collect());
    let mut meta = extract_metadata(&runs);
    if let Some(video_id) = video_id {
        return Some(make_item(
            title,
            meta,
            playable_kind(renderer),
            Some(video_id),
            browse_id,
        ));
    }
    let browse_id = browse_id?;
    meta.year = extract_year(&runs);
    let kind = classify_browse(&browse_id, page_type.as_deref());
    let video_id = (kind == SearchResultKind::Episode).then(|| {
        browse_id
            .strip_prefix("MPED")
            .unwrap_or(&browse_id)
            .to_string()
    });
    Some(make_item(title, meta, kind, video_id, Some(browse_id)))
}

/// Port of `YouTubeItemParser.parseNavigationButton` (the parseRenderer
/// entry check).
fn parse_navigation_button(renderer: &Value) -> Option<SearchResultItem> {
    let title = run_text(get(Some(renderer), "buttonText"))
        .or_else(|| run_text(get(Some(renderer), "text")))?;
    let endpoint = get(Some(renderer), "clickCommand")
        .filter(|value| value.is_object())
        .or_else(|| get(Some(renderer), "navigationEndpoint").filter(|value| value.is_object()));
    let browse_id = browse_id_of(endpoint)?;
    Some(make_item(
        title,
        Metadata::default(),
        SearchResultKind::Browse,
        None,
        Some(browse_id),
    ))
}

/// Port of `YouTubeItemParser.parseCategoryItem` (the top-level
/// `musicCategoryListItemRenderer`/`musicNavigationButtonRenderer`
/// wrappers).
fn parse_category_item(renderer: &Value) -> Option<SearchResultItem> {
    let title = run_text(get(Some(renderer), "buttonText"))
        .or_else(|| run_text(get(Some(renderer), "text")))
        .or_else(|| run_text(get(Some(renderer), "title")))?;
    let endpoint = get(Some(renderer), "clickCommand")
        .filter(|value| value.is_object())
        .or_else(|| get(Some(renderer), "navigationEndpoint").filter(|value| value.is_object()))
        .or_else(|| get(Some(renderer), "onTap").filter(|value| value.is_object()));
    let browse_id = browse_id_of(endpoint)?;
    Some(make_item(
        title,
        Metadata::default(),
        SearchResultKind::Browse,
        None,
        Some(browse_id),
    ))
}

/// Port of `YouTubeItemParser.unwrapRenderer` (without the unported
/// multi-row wrapper).
fn unwrap_renderer(renderer: &Value) -> &Value {
    for key in [
        "musicResponsiveListItemRenderer",
        "musicTwoRowItemRenderer",
        "musicNavigationButtonRenderer",
    ] {
        if let Some(inner) = get(Some(renderer), key).filter(|value| value.is_object()) {
            return unwrap_renderer(inner);
        }
    }
    renderer
}

/// Port of `YouTubeItemParser.parseItem`/`parseRenderer` for the ported
/// renderer shapes (see the module docs for what is not ported).
fn parse_item(value: &Value) -> Option<SearchResultItem> {
    let obj = value.as_object()?;
    for key in [
        "musicCategoryListItemRenderer",
        "musicNavigationButtonRenderer",
    ] {
        if let Some(renderer) = obj.get(key).filter(|value| value.is_object()) {
            return parse_category_item(renderer);
        }
    }
    let renderer = unwrap_renderer(value);
    if let Some(item) = parse_navigation_button(renderer) {
        return Some(item);
    }
    if get(Some(renderer), "flexColumns").is_some()
        || get(Some(renderer), "playlistItemData").is_some()
    {
        parse_responsive_item(renderer)
    } else {
        parse_two_row_item(renderer)
    }
}

/// Port of `YouTubeSearchParser.withoutCardTypeLabel`: strips the leading
/// localized row-type runs (up to and including the first bullet run) from
/// a card subtitle, unless any of them is linked.
fn without_card_type_label(subtitle: &Value) -> Value {
    let Some(obj) = subtitle.as_object() else {
        return subtitle.clone();
    };
    let Some(runs) = obj.get("runs").and_then(Value::as_array) else {
        return subtitle.clone();
    };
    let separator = runs.iter().position(|run| {
        get(Some(run), "text")
            .and_then(primitive_text)
            .map(|text| text.contains('•'))
            .unwrap_or(false)
    });
    let type_runs = match separator {
        Some(index) => &runs[..=index],
        None => &runs[..],
    };
    if type_runs
        .iter()
        .any(|run| get(Some(run), "navigationEndpoint").is_some())
    {
        return subtitle.clone();
    }
    let Some(index) = separator else {
        let mut copy = obj.clone();
        copy.insert("runs".to_string(), Value::Array(Vec::new()));
        return Value::Object(copy);
    };
    let boundary = runs[index].as_object().cloned().unwrap_or_default();
    let boundary_text = boundary
        .get("text")
        .and_then(primitive_text)
        .unwrap_or_default();
    let remaining = boundary_text
        .split_once('•')
        .map(|(_, rest)| rest.trim_start())
        .unwrap_or("");
    let mut metadata_runs: Vec<Value> = Vec::new();
    if !remaining.trim().is_empty() {
        let mut boundary_copy = boundary;
        boundary_copy.insert("text".to_string(), Value::String(remaining.to_string()));
        metadata_runs.push(Value::Object(boundary_copy));
    }
    metadata_runs.extend(runs[index + 1..].iter().cloned());
    let mut copy = obj.clone();
    copy.insert("runs".to_string(), Value::Array(metadata_runs));
    Value::Object(copy)
}

/// Port of `YouTubeSearchParser.parseCardShelfItem`: builds the synthetic
/// two-row item from the card shelf's title, onTap/title endpoint,
/// thumbnail, subtitle and badges, then parses it.
fn parse_card_shelf_item(card_shelf: &Value) -> Option<SearchResultItem> {
    let card = card_shelf.as_object()?;
    let mut synthetic = Map::new();
    if let Some(title) = card.get("title").filter(|value| value.is_object()) {
        synthetic.insert("title".to_string(), title.clone());
    }
    let nav = card
        .get("onTap")
        .filter(|value| value.is_object())
        .cloned()
        .or_else(|| {
            get(card.get("title"), "runs")
                .and_then(Value::as_array)
                .and_then(|runs| runs.first())
                .and_then(|run| get(Some(run), "navigationEndpoint"))
                .filter(|value| value.is_object())
                .cloned()
        });
    if let Some(nav) = &nav {
        synthetic.insert("navigationEndpoint".to_string(), nav.clone());
    }
    if let Some(thumbnail) = card.get("thumbnail").filter(|value| value.is_object()) {
        synthetic.insert("thumbnail".to_string(), thumbnail.clone());
    }
    if let Some(subtitle) = card.get("subtitle").filter(|value| value.is_object()) {
        let subtitle = if nav
            .as_ref()
            .is_some_and(|nav| find_first_object(nav, "watchEndpoint").is_some())
        {
            without_card_type_label(subtitle)
        } else {
            subtitle.clone()
        };
        synthetic.insert("subtitle".to_string(), subtitle);
    }
    for key in ["badges", "subtitleBadges"] {
        if let Some(value) = card.get(key) {
            synthetic.insert(key.to_string(), value.clone());
        }
    }
    parse_item(&Value::Object(synthetic))
}

/// Port of `YouTubeResponseParser.tabSectionList` with the original's
/// defaults (tab index 0, no selected-tab preference).
fn tab_section_list(renderer: &Value) -> Option<&Value> {
    let tabs = get(Some(renderer), "tabs")?.as_array()?;
    let tab = tabs.first()?.as_object()?;
    let tab_renderer = tab.get("tabRenderer")?.as_object()?;
    let content = tab_renderer.get("content")?.as_object()?;
    content
        .get("sectionListRenderer")
        .filter(|value| value.is_object())
}

/// Port of `YouTubeResponseParser.searchSections`: the section list inside
/// the search tabs, or a bare `sectionListRenderer`.
fn search_sections(root: &Value) -> Option<&Vec<Value>> {
    let contents = get(Some(root), "contents")?;
    let section_list = get(Some(contents), "tabbedSearchResultsRenderer")
        .and_then(tab_section_list)
        .or_else(|| get(Some(contents), "sectionListRenderer").filter(|value| value.is_object()))?;
    get(Some(section_list), "contents").and_then(Value::as_array)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the anonymous search capture of the crate's fixtures.
    fn fixture() -> String {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/fixtures/search-daft-punk.json"
        );
        std::fs::read_to_string(path)
            .unwrap_or_else(|error| panic!("failed to read fixture search-daft-punk.json: {error}"))
    }

    fn parse_fixture() -> SearchResults {
        parse_search_results(&fixture()).expect("fixture must parse")
    }

    #[test]
    fn parses_fixture_item_count_and_top_result() {
        let results = parse_fixture();
        assert_eq!(results.items.len(), 33);
        // The card shelf top result comes first, like parseSearchResponse.
        let top = &results.items[0];
        assert_eq!(top.title, "Daft Punk");
        assert_eq!(top.kind, SearchResultKind::Artist);
        assert_eq!(top.browse_id.as_deref(), Some("UCRr1xG_2WIDs18a6cIiCxeA"));
        assert_eq!(top.video_id, None);
        assert_eq!(top.type_label.as_deref(), Some("Artist"));
        assert_eq!(
            top.play_count_text.as_deref(),
            Some("71.8M monthly audience")
        );
        assert!(top.artists.is_empty());
    }

    #[test]
    fn parses_card_shelf_songs() {
        let results = parse_fixture();
        // The three card-shelf songs carry duration and play count but no
        // linked artist (the original completes them at operation level).
        let first = &results.items[1];
        assert_eq!(first.title, "One More Time");
        assert_eq!(first.kind, SearchResultKind::Song);
        assert_eq!(first.video_id.as_deref(), Some("fa5IWHDbftI"));
        assert_eq!(first.duration_seconds, Some(321));
        assert_eq!(first.play_count_text.as_deref(), Some("870M plays"));
        assert_eq!(first.type_label.as_deref(), Some("Song"));
        assert!(first.artists.is_empty());
        let third = &results.items[3];
        assert_eq!(
            third.title,
            "Get Lucky (Radio Edit - feat. Pharrell Williams and Nile Rodgers)"
        );
        assert_eq!(third.video_id.as_deref(), Some("Rgrt_8mXrK8"));
        assert_eq!(third.duration_seconds, Some(249));
        assert_eq!(third.play_count_text.as_deref(), Some("1.9B plays"));
    }

    #[test]
    fn parses_song_with_multiple_linked_artists() {
        let results = parse_fixture();
        let item = results
            .items
            .iter()
            .find(|item| item.title == "Instant Crush (feat. Julian Casablancas)")
            .expect("Instant Crush row must exist");
        assert_eq!(item.kind, SearchResultKind::Song);
        assert_eq!(item.video_id.as_deref(), Some("khnokW3Mw24"));
        assert_eq!(item.play_count_text.as_deref(), Some("1.2B plays"));
        assert_eq!(
            item.artists,
            vec![
                SearchArtist {
                    name: "Daft Punk".to_string(),
                    browse_id: Some("UCRr1xG_2WIDs18a6cIiCxeA".to_string()),
                },
                SearchArtist {
                    name: "Julian Casablancas".to_string(),
                    browse_id: Some("UCWhpbdGLnR8XtXLr0yl2nYA".to_string()),
                },
            ]
        );
    }

    #[test]
    fn parses_albums_with_year_and_artist() {
        let results = parse_fixture();
        let discovery = results
            .items
            .iter()
            .find(|item| item.title == "Discovery")
            .expect("Discovery row must exist");
        assert_eq!(discovery.kind, SearchResultKind::Album);
        assert_eq!(discovery.browse_id.as_deref(), Some("MPREb_7ltM34kr0mH"));
        assert_eq!(discovery.video_id, None);
        assert_eq!(discovery.year.as_deref(), Some("2001"));
        assert_eq!(discovery.type_label.as_deref(), Some("Album"));
        assert_eq!(
            discovery.artists,
            vec![SearchArtist {
                name: "Daft Punk".to_string(),
                browse_id: Some("UCRr1xG_2WIDs18a6cIiCxeA".to_string()),
            }]
        );
        let ram = results
            .items
            .iter()
            .find(|item| item.title == "Random Access Memories")
            .expect("Random Access Memories row must exist");
        assert_eq!(ram.kind, SearchResultKind::Album);
        assert_eq!(ram.browse_id.as_deref(), Some("MPREb_K8qWMWVqXGi"));
        assert_eq!(ram.year.as_deref(), Some("2013"));
        let homework = results
            .items
            .iter()
            .find(|item| item.title == "Homework (25th Anniversary Edition)")
            .expect("Homework row must exist");
        assert_eq!(homework.year.as_deref(), Some("1997"));
    }

    #[test]
    fn parses_artist_rows() {
        let results = parse_fixture();
        let weeknd = results
            .items
            .iter()
            .find(|item| item.title == "The Weeknd")
            .expect("The Weeknd row must exist");
        assert_eq!(weeknd.kind, SearchResultKind::Artist);
        assert_eq!(
            weeknd.browse_id.as_deref(),
            Some("UClYV6hHlupm_S_ObS1W-DYw")
        );
        assert_eq!(
            weeknd.play_count_text.as_deref(),
            Some("274M monthly audience")
        );
        assert_eq!(weeknd.type_label.as_deref(), Some("Artist"));
        assert!(weeknd.artists.is_empty());
        // Profile rows map to Artist like the original's browseItem, with
        // the raw label kept in type_label.
        let profile = results
            .items
            .iter()
            .find(|item| item.title == "Azulura Daft Punk")
            .expect("profile row must exist");
        assert_eq!(profile.kind, SearchResultKind::Artist);
        assert_eq!(profile.type_label.as_deref(), Some("Profile"));
        assert_eq!(
            profile.artists,
            vec![SearchArtist {
                name: "@AzuluraDaftPunk".to_string(),
                browse_id: None,
            }]
        );
    }

    #[test]
    fn parses_video_rows() {
        let results = parse_fixture();
        let video = results
            .items
            .iter()
            .find(|item| item.title == "One More Time" && item.kind == SearchResultKind::Video)
            .expect("video row must exist");
        assert_eq!(video.video_id.as_deref(), Some("FGBhQbmPwH8"));
        assert_eq!(video.type_label.as_deref(), Some("Video"));
        assert_eq!(video.play_count_text.as_deref(), Some("631M views"));
        assert_eq!(
            video.artists,
            vec![SearchArtist {
                name: "Daft Punk".to_string(),
                browse_id: Some("UCRr1xG_2WIDs18a6cIiCxeA".to_string()),
            }]
        );
    }

    #[test]
    fn parses_episode_rows() {
        let results = parse_fixture();
        let episode = results
            .items
            .iter()
            .find(|item| item.title == "Daft Punk's Electronic Robots Evolution")
            .expect("episode row must exist");
        assert_eq!(episode.kind, SearchResultKind::Episode);
        assert_eq!(episode.video_id.as_deref(), Some("yo2rM1F2gSY"));
        assert_eq!(episode.browse_id, None);
        assert_eq!(episode.type_label.as_deref(), Some("Episode"));
        // The podcast-show link and the date run never become artists.
        assert!(episode.artists.is_empty());
    }

    #[test]
    fn parses_playlist_and_podcast_rows() {
        let results = parse_fixture();
        let playlist = results
            .items
            .iter()
            .find(|item| item.title == "Best Of Daft Punk")
            .expect("playlist row must exist");
        assert_eq!(playlist.kind, SearchResultKind::Playlist);
        assert_eq!(
            playlist.browse_id.as_deref(),
            Some("VLPLdXJrX9OsbOVq2TKvUc3xGUp2Rm8nTUVh")
        );
        assert_eq!(playlist.play_count_text.as_deref(), Some("5.9M views"));
        assert_eq!(
            playlist.artists,
            vec![SearchArtist {
                name: "misterepicpants".to_string(),
                browse_id: Some("UC8TvRAUfEhL4LtWN9o1l60w".to_string()),
            }]
        );
        let podcast = results
            .items
            .iter()
            .find(|item| item.title == "Diverse Dialogues with Arjun")
            .expect("podcast row must exist");
        assert_eq!(podcast.kind, SearchResultKind::Podcast);
        assert_eq!(
            podcast.browse_id.as_deref(),
            Some("MPSPPLF-k788jjWcWPsjBwzDlvNSC1Shd5o9PK")
        );
        assert_eq!(podcast.type_label.as_deref(), Some("Podcast"));
        assert_eq!(
            podcast.artists,
            vec![SearchArtist {
                name: "Arjun P Sreeraj".to_string(),
                browse_id: Some("UCn9nfjhr7JGfhm_vb-yjsjQ".to_string()),
            }]
        );
    }

    #[test]
    fn parses_fixture_type_distribution() {
        let results = parse_fixture();
        let count = |kind: SearchResultKind| {
            results
                .items
                .iter()
                .filter(|item| item.kind == kind)
                .count()
        };
        assert_eq!(count(SearchResultKind::Song), 8);
        assert_eq!(count(SearchResultKind::Video), 3);
        assert_eq!(count(SearchResultKind::Album), 3);
        assert_eq!(count(SearchResultKind::Playlist), 6);
        assert_eq!(count(SearchResultKind::Artist), 7);
        assert_eq!(count(SearchResultKind::Episode), 3);
        assert_eq!(count(SearchResultKind::Podcast), 3);
        assert_eq!(count(SearchResultKind::Browse), 0);
    }

    #[test]
    fn rejects_invalid_json() {
        assert!(matches!(
            parse_search_results("this is not json"),
            Err(ParseError::InvalidJson(_))
        ));
    }

    #[test]
    fn rejects_response_without_contents() {
        assert_eq!(parse_search_results("{}"), Err(ParseError::MissingHeader));
        assert_eq!(
            parse_search_results(r#"{"contents":{}}"#),
            Err(ParseError::MissingHeader)
        );
        assert_eq!(
            parse_search_results(r#"{"contents":{"tabbedSearchResultsRenderer":{"tabs":[]}}}"#),
            Err(ParseError::MissingHeader)
        );
    }

    #[test]
    fn parses_bare_section_list_and_empty_results() {
        // A bare sectionListRenderer (no tabs) is a valid search response
        // shape; an empty section list yields empty results, not an error.
        let json = r#"{"contents":{"sectionListRenderer":{"contents":[]}}}"#;
        let results = parse_search_results(json).unwrap();
        assert!(results.items.is_empty());
    }

    #[test]
    fn parses_responsive_row_without_endpoints_as_dropped() {
        // A row without any watch or browse endpoint matches no item shape
        // and is skipped like the original's parseItem returning null.
        let json = r#"{"contents":{"sectionListRenderer":{"contents":[{"itemSectionRenderer":{"contents":[{"musicResponsiveListItemRenderer":{"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Orphan"}]}}}]}}]}}]}}}"#;
        let results = parse_search_results(json).unwrap();
        assert!(results.items.is_empty());
    }

    #[test]
    fn parses_synthetic_mped_episode_browse_row() {
        // A browse-typed episode keeps the browse id without the MPED
        // prefix as its video id, like the original's EpisodeItem.id.
        let json = r#"{"contents":{"sectionListRenderer":{"contents":[{"itemSectionRenderer":{"contents":[{"musicResponsiveListItemRenderer":{"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Episode Title"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Episode"}]}}}],"navigationEndpoint":{"browseEndpoint":{"browseId":"MPEDabc123","browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{"pageType":"MUSIC_PAGE_TYPE_NON_MUSIC_AUDIO_TRACK_PAGE"}}}}}}]}}]}}}"#;
        let results = parse_search_results(json).unwrap();
        assert_eq!(results.items.len(), 1);
        let item = &results.items[0];
        assert_eq!(item.kind, SearchResultKind::Episode);
        assert_eq!(item.video_id.as_deref(), Some("abc123"));
        assert_eq!(item.browse_id.as_deref(), Some("MPEDabc123"));
        assert_eq!(item.type_label.as_deref(), Some("Episode"));
    }
}
