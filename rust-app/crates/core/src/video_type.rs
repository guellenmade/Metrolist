//! Music video type classification, ported from the original's
//! `model/VideoType.kt` (43 lines, fully ported including check order).
//!
//! The original uppercases and trims the raw value, removes one
//! `MUSIC_VIDEO_TYPE_` prefix, then checks marker lists **in a fixed
//! order** (OMV → UGC → ATV → PODCAST → LIVE → VIDEO) using substring
//! containment. The order is behavior-relevant (e.g.
//! `OFFICIAL_SOURCE_MUSIC_VIDEO` contains `VIDEO` but must classify as
//! OMV), so the order is preserved exactly.

/// Classification of a track's video type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicVideoType {
    /// Official music video (OMV / official source).
    Omv,
    /// User-generated content.
    Ugc,
    /// Plain video.
    Video,
    /// Live stream.
    Live,
    /// Artist TV (ATV).
    Atv,
    /// Podcast episode.
    PodcastEpisode,
    /// Anything else or unparseable.
    Unknown,
}

const OMV_MARKERS: [&str; 3] = ["OMV", "OFFICIAL_SOURCE_MUSIC_VIDEO", "OFFICIAL_SOURCE"];
const UGC_MARKERS: [&str; 2] = ["UGC", "USER_GENERATED"];
const VIDEO_MARKERS: [&str; 2] = ["VIDEO", "VIDEOS"];
const LIVE_MARKERS: [&str; 1] = ["LIVE"];
const ATV_MARKERS: [&str; 1] = ["ATV"];
const PODCAST_MARKERS: [&str; 2] = ["PODCAST_EPISODE", "PODCAST"];

/// Parses a raw video type string like the original's
/// `parseMusicVideoType`: uppercase + trim, blank → Unknown, one
/// `MUSIC_VIDEO_TYPE_` prefix removed, then marker containment in the
/// original's fixed order.
pub fn parse_music_video_type(raw: Option<&str>) -> MusicVideoType {
    let uppercased = raw.map(str::to_uppercase).unwrap_or_default();
    let typ = uppercased.trim();
    if typ.is_empty() {
        return MusicVideoType::Unknown;
    }
    let normalized = typ.strip_prefix("MUSIC_VIDEO_TYPE_").unwrap_or(typ);
    if OMV_MARKERS.iter().any(|m| normalized.contains(m)) {
        return MusicVideoType::Omv;
    }
    if UGC_MARKERS.iter().any(|m| normalized.contains(m)) {
        return MusicVideoType::Ugc;
    }
    if ATV_MARKERS.iter().any(|m| normalized.contains(m)) {
        return MusicVideoType::Atv;
    }
    if PODCAST_MARKERS.iter().any(|m| normalized.contains(m)) {
        return MusicVideoType::PodcastEpisode;
    }
    if LIVE_MARKERS.iter().any(|m| normalized.contains(m)) {
        return MusicVideoType::Live;
    }
    if VIDEO_MARKERS.iter().any(|m| normalized.contains(m)) {
        return MusicVideoType::Video;
    }
    MusicVideoType::Unknown
}

/// Original `isVideoType`: OMV, UGC, VIDEO and LIVE count as video types.
pub fn is_video_type(raw: Option<&str>) -> bool {
    matches!(
        parse_music_video_type(raw),
        MusicVideoType::Omv | MusicVideoType::Ugc | MusicVideoType::Video | MusicVideoType::Live
    )
}

/// Original `isLiveType`.
pub fn is_live_type(raw: Option<&str>) -> bool {
    parse_music_video_type(raw) == MusicVideoType::Live
}

/// Original `isOfficialVideoType`.
pub fn is_official_video_type(raw: Option<&str>) -> bool {
    parse_music_video_type(raw) == MusicVideoType::Omv
}

/// Original `isUploadedType`: exact match (after uppercase/trim) on
/// `MUSIC_VIDEO_TYPE_PRIVATELY_OWNED_TRACK` — notably *without* prefix
/// removal, so this is independent of [`parse_music_video_type`].
pub fn is_uploaded_type(raw: Option<&str>) -> bool {
    raw.map(str::to_uppercase)
        .map(|s| s.trim().to_string())
        .as_deref()
        == Some("MUSIC_VIDEO_TYPE_PRIVATELY_OWNED_TRACK")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_empty_and_blank_are_unknown() {
        assert_eq!(parse_music_video_type(None), MusicVideoType::Unknown);
        assert_eq!(parse_music_video_type(Some("")), MusicVideoType::Unknown);
        assert_eq!(parse_music_video_type(Some("   ")), MusicVideoType::Unknown);
        // prefix alone: not blank before removal, empty after → no marker
        assert_eq!(
            parse_music_video_type(Some("MUSIC_VIDEO_TYPE_")),
            MusicVideoType::Unknown
        );
    }

    #[test]
    fn marker_classification_in_original_order() {
        assert_eq!(
            parse_music_video_type(Some("MUSIC_VIDEO_TYPE_OMV")),
            MusicVideoType::Omv
        );
        assert_eq!(parse_music_video_type(Some("omv")), MusicVideoType::Omv);
        assert_eq!(
            parse_music_video_type(Some("MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC_VIDEO")),
            MusicVideoType::Omv // OMV checked before VIDEO
        );
        assert_eq!(
            parse_music_video_type(Some("MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE")),
            MusicVideoType::Omv
        );
        assert_eq!(
            parse_music_video_type(Some("MUSIC_VIDEO_TYPE_UGC")),
            MusicVideoType::Ugc
        );
        assert_eq!(
            parse_music_video_type(Some("USER_GENERATED_CONTENT")),
            MusicVideoType::Ugc
        );
        assert_eq!(
            parse_music_video_type(Some("MUSIC_VIDEO_TYPE_ATV")),
            MusicVideoType::Atv
        );
        assert_eq!(
            parse_music_video_type(Some("MUSIC_VIDEO_TYPE_PODCAST_EPISODE")),
            MusicVideoType::PodcastEpisode
        );
        assert_eq!(
            parse_music_video_type(Some("PODCAST")),
            MusicVideoType::PodcastEpisode
        );
        assert_eq!(
            parse_music_video_type(Some("MUSIC_VIDEO_TYPE_LIVE")),
            MusicVideoType::Live
        );
        assert_eq!(
            parse_music_video_type(Some("LIVE_STREAM")),
            MusicVideoType::Live
        );
        assert_eq!(
            parse_music_video_type(Some("MUSIC_VIDEO_TYPE_VIDEO")),
            MusicVideoType::Video
        );
        assert_eq!(
            parse_music_video_type(Some("VIDEOS")),
            MusicVideoType::Video
        );
        assert_eq!(
            parse_music_video_type(Some("SOMETHING_ELSE")),
            MusicVideoType::Unknown
        );
    }

    #[test]
    fn live_beats_video_when_both_markers_present() {
        // LIVE is checked before VIDEO in the original.
        assert_eq!(
            parse_music_video_type(Some("LIVE_VIDEO")),
            MusicVideoType::Live
        );
    }

    #[test]
    fn predicate_functions_match_original() {
        assert!(is_video_type(Some("MUSIC_VIDEO_TYPE_OMV")));
        assert!(is_video_type(Some("MUSIC_VIDEO_TYPE_UGC")));
        assert!(is_video_type(Some("MUSIC_VIDEO_TYPE_VIDEO")));
        assert!(is_video_type(Some("MUSIC_VIDEO_TYPE_LIVE")));
        assert!(!is_video_type(Some("MUSIC_VIDEO_TYPE_ATV")));
        assert!(!is_video_type(Some("MUSIC_VIDEO_TYPE_PODCAST_EPISODE")));
        assert!(!is_video_type(None));

        assert!(is_live_type(Some("MUSIC_VIDEO_TYPE_LIVE")));
        assert!(!is_live_type(Some("MUSIC_VIDEO_TYPE_VIDEO")));

        assert!(is_official_video_type(Some("MUSIC_VIDEO_TYPE_OMV")));
        assert!(!is_official_video_type(Some("MUSIC_VIDEO_TYPE_UGC")));

        // Uploaded tracks: exact match without prefix removal, and the
        // parser itself classifies them as Unknown.
        assert!(is_uploaded_type(Some(
            "MUSIC_VIDEO_TYPE_PRIVATELY_OWNED_TRACK"
        )));
        assert!(is_uploaded_type(Some(
            "music_video_type_privately_owned_track"
        )));
        assert!(!is_uploaded_type(Some("PRIVATELY_OWNED_TRACK")));
        assert!(!is_uploaded_type(None));
        assert_eq!(
            parse_music_video_type(Some("MUSIC_VIDEO_TYPE_PRIVATELY_OWNED_TRACK")),
            MusicVideoType::Unknown
        );
    }

    #[test]
    fn trim_and_case_are_applied() {
        assert_eq!(
            parse_music_video_type(Some("  music_video_type_live  ")),
            MusicVideoType::Live
        );
    }
}
