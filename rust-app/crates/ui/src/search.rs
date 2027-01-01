//! Search screen data loading: anonymous Innertube `search` fetch through
//! the ported client, parsed with the verified `parse_search_results` and
//! flattened into the Slint row model. Mirrors home.rs; see there for the
//! public-key/locale notes.

use metrolist_youtube::{
    parse_search_results, InnerTubeClient, SearchResultItem, SearchResultKind, UreqTransport,
    CLIENT_NAME_WEB_REMIX,
};
use slint::ComponentHandle;

use crate::home::{HomeError, INNERTUBE_API_KEY, LIVE_CLIENT_VERSION};
use crate::locale::content_locale;
use crate::AppWindow;

/// Search screen states mirrored to Slint (`search-state` property).
pub const STATE_IDLE: i32 = 0;
pub const STATE_LOADING: i32 = 1;
pub const STATE_READY: i32 = 2;
pub const STATE_ERROR: i32 = 3;

/// Fetches search results for `query` (anonymous, read-only).
pub fn fetch_search(query: &str) -> Result<Vec<SearchResultItem>, HomeError> {
    let (language, country) = content_locale();
    let client = InnerTubeClient::new(
        UreqTransport::new(),
        INNERTUBE_API_KEY,
        CLIENT_NAME_WEB_REMIX,
        LIVE_CLIENT_VERSION,
        language,
        country,
    );
    let body = client.search(query)?;
    Ok(parse_search_results(&body)?.items)
}

/// One row of the flattened search model shown in Slint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRowData {
    /// Result kind label (the raw `type_label` when present, else the kind
    /// name).
    pub kind: String,
    pub title: String,
    pub subtitle: String,
}

/// Display name of a result kind (used when the response carries no raw
/// type label).
fn kind_name(kind: SearchResultKind) -> &'static str {
    match kind {
        SearchResultKind::Song => "Song",
        SearchResultKind::Video => "Video",
        SearchResultKind::Artist => "Artist",
        SearchResultKind::Album => "Album",
        SearchResultKind::Playlist => "Playlist",
        SearchResultKind::Episode => "Episode",
        SearchResultKind::Podcast => "Podcast",
        SearchResultKind::Browse => "Browse",
    }
}

/// Flattens parsed search results into display rows: kind label, title and
/// a subtitle of artist names plus optional year/play-count, joined with
/// " • " (Artwork and duration rows are later polish slices).
pub fn flatten_results(items: &[SearchResultItem]) -> Vec<SearchRowData> {
    items
        .iter()
        .map(|item| {
            let kind = item
                .type_label
                .clone()
                .unwrap_or_else(|| kind_name(item.kind).to_string());
            let mut subtitle_parts: Vec<String> = item
                .artists
                .iter()
                .map(|artist| artist.name.clone())
                .collect();
            if let Some(year) = &item.year {
                subtitle_parts.push(year.clone());
            }
            if let Some(play_count) = &item.play_count_text {
                subtitle_parts.push(play_count.clone());
            }
            SearchRowData {
                kind,
                title: item.title.clone(),
                subtitle: subtitle_parts.join(" • "),
            }
        })
        .collect()
}

/// Converts flattened rows into the generated Slint `SearchRow` struct.
pub fn to_slint_rows(rows: Vec<SearchRowData>) -> Vec<crate::SearchRow> {
    rows.into_iter()
        .map(|row| crate::SearchRow {
            kind: row.kind.into(),
            title: row.title.into(),
            subtitle: row.subtitle.into(),
        })
        .collect()
}

/// Loads search results for `query` on a background thread and pushes them
/// into the window's `search-rows` model on the event loop. Sets
/// `search-state` to [`STATE_READY`] on success or [`STATE_ERROR`] (with
/// `search-error-detail`) on failure.
pub fn load_search(window: &AppWindow, query: String) {
    if query.trim().is_empty() {
        return;
    }
    window.set_search_state(STATE_LOADING);
    let weak = window.as_weak();
    std::thread::spawn(move || {
        let result = fetch_search(&query).map(|items| flatten_results(&items));
        let _ = weak.upgrade_in_event_loop(move |window| match result {
            Ok(rows) => {
                window.set_search_rows(slint::ModelRc::new(slint::VecModel::from(to_slint_rows(
                    rows,
                ))));
                window.set_search_state(STATE_READY);
            }
            Err(error) => {
                window.set_search_error_detail(error.to_string().into());
                window.set_search_state(STATE_ERROR);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use metrolist_youtube::SearchArtist;

    fn item(kind: SearchResultKind, title: &str, artists: &[&str]) -> SearchResultItem {
        SearchResultItem {
            title: title.to_string(),
            artists: artists
                .iter()
                .map(|name| SearchArtist {
                    name: name.to_string(),
                    browse_id: None,
                })
                .collect(),
            kind,
            video_id: None,
            browse_id: None,
            duration_seconds: None,
            play_count_text: None,
            year: None,
            type_label: None,
        }
    }

    #[test]
    fn flatten_results_builds_kind_title_and_subtitle() {
        let items = [
            item(SearchResultKind::Song, "One More Time", &["Daft Punk"]),
            item(
                SearchResultKind::Album,
                "Discovery",
                &["Daft Punk", "Roman Bartholomew"],
            ),
        ];
        let mut album = items[1].clone();
        album.year = Some("2001".to_string());
        album.play_count_text = Some("1.2M plays".to_string());
        album.type_label = Some("Album".to_string());
        let items = [items[0].clone(), album];

        let rows = flatten_results(&items);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].kind, "Song");
        assert_eq!(rows[0].title, "One More Time");
        assert_eq!(rows[0].subtitle, "Daft Punk");
        assert_eq!(rows[1].kind, "Album");
        assert_eq!(
            rows[1].subtitle,
            "Daft Punk • Roman Bartholomew • 2001 • 1.2M plays"
        );
    }

    #[test]
    fn flatten_results_uses_kind_name_without_type_label() {
        let items = [item(SearchResultKind::Podcast, "Show", &[])];
        let rows = flatten_results(&items);
        assert_eq!(rows[0].kind, "Podcast");
        assert_eq!(rows[0].subtitle, "");
    }

    #[test]
    fn to_slint_rows_converts_fields() {
        let rows = to_slint_rows(vec![SearchRowData {
            kind: "Song".into(),
            title: "Title".into(),
            subtitle: "Artist".into(),
        }]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind.as_str(), "Song");
        assert_eq!(rows[0].title.as_str(), "Title");
        assert_eq!(rows[0].subtitle.as_str(), "Artist");
    }

    /// Opt-in live test: real anonymous search against music.youtube.com
    /// (read-only). Run manually with
    /// `cargo test -p metrolist-ui -- --ignored search_live`.
    /// Plain `#[ignore]` because the reason-string form needs Rust 1.88
    /// (workspace MSRV is 1.85).
    #[test]
    #[ignore]
    fn search_live_fetch_returns_results() {
        let items = fetch_search("Daft Punk").expect("live anonymous search");
        assert!(!items.is_empty(), "live search should return results");
        let rows = flatten_results(&items);
        assert!(rows.iter().any(|row| !row.title.is_empty()));
    }
}
