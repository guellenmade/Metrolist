//! Public setting key registry ported from the Kotlin original.
//!
//! [`PUBLIC_SETTING_KEYS`] ports the public preference keys of
//! `PreferenceKeys.kt`: all `val XxxKey = "..."` string literals (the enum
//! definitions there are no keys). Ten of those literals are secret keys and
//! are excluded here — they live in [`crate::keys::SECRET_SETTING_KEYS`] and
//! are routed to the platform secret store instead of the public
//! `settings.properties`.
//!
//! Additionally included are the well-known public keys the original
//! references without declaring them in `PreferenceKeys.kt`:
//! `themeMode`, `contentLanguage` and `desktopOnboardingComplete` are
//! property-name keys of the `preference` delegate in `Settings.kt`
//! (`val name = key ?: property.name`), and `pureBlack` is a legacy key still
//! honored by `LegacySettingsMigration.kt` / `Settings.kt`.

use std::collections::HashSet;
use std::sync::OnceLock;

/// The public setting keys of the original, sorted, without duplicates and
/// without the secret keys from [`crate::keys::SECRET_SETTING_KEYS`].
pub const PUBLIC_SETTING_KEYS: &[&str] = &[
    "activeLyricsAboveArtwork",
    "activeLyricsTextPosition",
    "addToQueueBeforeUpcoming",
    "aiSlopBlocklistCache",
    "aiSlopBlocklistUpdatedAt",
    "albumFilter",
    "androidActiveFontId",
    "androidAutoPinnedPlaylistPlaybackMode",
    "androidAutoPinnedPlaylistsJson",
    "androidAutoSongPlaybackMode",
    "androidAutoTargetPlaylist",
    "androidAutoVoiceSearchNameConflict",
    "androidCustomFontFile",
    "androidCustomFontName",
    "androidLastStorageAudit",
    "androidLastTrackedPlaylistSync",
    "androidRefreshRateMode",
    "androidStorageAuditLocation",
    "animatedArtworkCacheSize",
    "animatedCoverCacheJson",
    "animatedCoverCacheSize",
    "animatedCoverResolution",
    "appIcon",
    "appLanguage",
    "appleMusicArtistCacheJson",
    "appleMusicArtistVideoResolution",
    "artistFilter",
    "artistNameAliasesJson",
    "audioBoostDb",
    "audioOffloadFailedBuild",
    "audioOutputDevice",
    "audioOutputDeviceName",
    "audioTrackPlaybackParams",
    "autoBackupEnabled",
    "autoBackupFrequency",
    "autoBackupLastSuccessEpoch",
    "autoDownloadPlaylistAdditions",
    "autoInstallUpdates",
    "autoPureBlack",
    "automixMobileData",
    "blockAiSlopArtists",
    "blockedArtistsUndoHintShown",
    "blockedSongsUndoHintShown",
    "blockedUsersUndoHintShown",
    "cachedCollectionSort",
    "cachedCollectionSortDirection",
    "cachedSongsCustomOrder",
    "canvasCacheSize",
    "canvasContentOrder",
    "canvasEnabledSources",
    "carLightsAutoConnect",
    "carLightsCentralRole",
    "carLightsDeviceAddress",
    "carLightsDeviceName",
    "carLightsDoorsRole",
    "carLightsEnabled",
    "carLightsRearRole",
    "carLightsVivid",
    "castEnabled",
    "castVolumeStep",
    "classicRecommendations",
    "collectionCoversJson",
    "contentLanguage",
    "databaseLikesRecoveryVersion",
    "defaultOpenTab",
    "deletedPlaylistIdsJson",
    "density_scale_factor",
    "desktopLyricsPaneWidth",
    "desktopOnboardingComplete",
    "desktopQueuePaneWidth",
    "desktopRenderBackend",
    "desktopStoppedDownloadIdsJson",
    "desktopWindowPlacement",
    "desktopWindowPosition",
    "deviceConnectDefaultDeviceId",
    "deviceConnectExperimentalEnabled",
    "deviceConnectServerPort",
    "devtoolsBenchmarkClients",
    "devtoolsPlaybackClient",
    "devtoolsUnlocked",
    "disableAnimatedArtworkOnMobileData",
    "discordAlbumTemplate",
    "downloadQueueJson",
    "downloadedCollectionSort",
    "downloadedCollectionSortDirection",
    "enableAppleMusicArtistArtwork",
    "enableAppleMusicArtistVideos",
    "enableHapticFeedback",
    "enableLandscapeScaling",
    "equalizerActiveProfileId",
    "equalizerCurrentProfileJson",
    "equalizerEnabled",
    "equalizerProfilesJson",
    "explicitOnly",
    "expressiveMiniPlayerArtworkPlayback",
    "expressiveMiniPlayerCookieArtwork",
    "expressiveMiniPlayerShapeMotion",
    "floatingNavBar",
    "floatingTopBar",
    "forceBottomNavBar",
    "githubNTransformConfigUrl",
    "globalLyricsOffsetMs",
    "grid_item_size",
    "hasNewUploads",
    "hiddenCanvasSongIdsJson",
    "hiddenHomeItemsJson",
    "hiddenHomeUndoHintShown",
    "hiddenLibraryUndoHintShown",
    "hideHomeGenreChips",
    "hideNonMusicalVideos",
    "hidePlaylistRecommendations",
    "hideRecentSearches",
    "hideShortSongs",
    "historyPlaylistsEnabled",
    "iosCustomFontFile",
    "iosCustomFontName",
    "iosCustomFontRevision",
    "iosErasedSecrets",
    "iosOnboardingComplete",
    "keepDownloadedPlaylistsJson",
    "keepPausedOnSongChange",
    "knownUploadIdsJson",
    "lastFmArtistCacheV2Json",
    "lastFmPhotoCacheJson",
    "lastLibraryRefreshAccount",
    "lastLibraryRefreshEpoch",
    "lastRemoteLibraryItemKeysJson",
    "libraryManualOrder",
    "library_grid_columns",
    "library_pinch_columns",
    "library_sort_direction",
    "library_sorting_by_filter",
    "library_views_by_filter",
    "likedSongSort",
    "likedSongSortDirection",
    "likedSongsCustomOrdersJson",
    "likedSongsOrderAccount",
    "likedSongsOrderCustomized",
    "likedSongsRecencyJson",
    "listenBrainzApiUrl",
    "listenTogetherEnabled",
    "loudnessLevel",
    "lyricsActiveByRealTiming",
    "lyricsAlwaysShowBackgroundLines",
    "lyricsNeutralColor",
    "lyricsPlusLighter",
    "lyricsProgressiveBlur",
    "lyricsShareImageStyle",
    "lyricsShowOriginalLyrics",
    "lyricsSimpMusicEnabled",
    "lyricsYoutubeCaptionsEnabled",
    "lyricsYoutubeMusicEnabled",
    "matugenTheme",
    "metroEasterEggUnlocked",
    "minimumSongDurationSeconds",
    "mixedPlaylistsJson",
    "monochromePlayerControls",
    "multilineSongTitles",
    "musicMembership",
    "musicVideoCacheJson",
    "musicVideoPlaybackEnabled",
    "musicVideoQuality",
    "offlineMode",
    "pauseOnMute",
    "pendingContinuePlayback",
    "pendingRemoteLibraryRemovalKeysJson",
    "pendingSongVotesJson",
    "persistentPlaybackPosition",
    "persistentPlaybackState",
    "pinMiniplayerOnHyprland",
    "playAlongsideOtherApps",
    "playVideosInMiniPlayer",
    "playbackClientHealthJson",
    "playbackClientStatsJson",
    "playbackClientStatsLaunches",
    "playbackPitch",
    "playbackSpeed",
    "playerActionsAtBottom",
    "playerConfigRemoteEtag",
    "playerConfigRemoteSourceUrl",
    "playlistCollectionSortingsJson",
    "playlistEditLock",
    "playlistPickerSort",
    "playlistPickerSortDirection",
    "playlistSongSortingsJson",
    "podcastSeekOnSkip",
    "preferWordSyncedLyrics",
    "promptContinuePlayback",
    "pureBlack",
    "queuedYouTubeHistoryJson",
    "recentPlayedSearchSongsJson",
    "remoteApiAllowNetwork",
    "remoteApiEnabled",
    "remoteApiMcpEnabled",
    "remoteApiPort",
    "replaceSystemPreviousWithLike",
    "resumeOnBluetoothConnect",
    "resumeOnOpenMode",
    "scrobblingEnabled",
    "seekDurationSeconds",
    "sentryEnabled",
    "showBottomNavHome",
    "showBottomNavLibrary",
    "showBottomNavSearch",
    "showExpressiveMiniPlayerLikeButton",
    "showExpressiveMiniPlayerNextButton",
    "showExpressiveMiniPlayerPlayPauseButton",
    "showExpressiveMiniPlayerPlaylistButton",
    "showExpressiveMiniPlayerPreviousButton",
    "showExpressiveMiniPlayerProgress",
    "showExpressiveMiniPlayerSubscribeButton",
    "showLyricsOnPlayer",
    "showMiniPlayerLikeButton",
    "showMiniPlayerPlaylistButton",
    "showMiniPlayerSubscribeButton",
    "showOnlySelectedHomeSections",
    "showPlayerCastButton",
    "showPlayerCollapseButton",
    "showPlayerVideoButton",
    "showTaskbarProgress",
    "skipSoundProofArtists",
    "sleepTimerDefaultFadeOut",
    "sleepTimerDefaultFinishCurrentSong",
    "sleepTimerDefaultMinutes",
    "sliderTrackThicknessDp",
    "slimNavBar",
    "songShareLink",
    "sonosphereEnabled",
    "sonosphereUseNowPlaying",
    "sonosphereUsername",
    "speedDialArtworkRefreshTimes",
    "speedDialSurprisePinned",
    "sponsorBlockEnabled",
    "supportPromptDismissed",
    "supportPromptLaunchThreshold",
    "supportPromptLaunches",
    "swipeToRemoveFromQueue",
    "swipeToRemoveSong",
    "swipeToSong",
    "tealDid",
    "tealEnabled",
    "tealHandle",
    "tealPdsUrl",
    "tealUseNowPlaying",
    "tempoPitchPresetsJson",
    "themeMode",
    "tokenLoginWarningDismissed",
    "updateInstallMethod",
    "useLegacyShuffle",
    "varispeed",
    "videoViewerVisible",
    "voiceSearchEnabled",
    "wrapped_card_dismissed_year",
    "wrapped_card_v141_reset",
    "youtubeCanvasQuality",
];

/// Returns the public key set (cached).
pub fn public_setting_keys() -> &'static HashSet<String> {
    static KEYS: OnceLock<HashSet<String>> = OnceLock::new();
    KEYS.get_or_init(|| PUBLIC_SETTING_KEYS.iter().map(|k| k.to_string()).collect())
}

/// Whether a key is a public setting key stored in `settings.properties`.
pub fn is_public_setting_key(key: &str) -> bool {
    PUBLIC_SETTING_KEYS.contains(&key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::SECRET_SETTING_KEYS;

    #[test]
    fn no_duplicates_and_sorted() {
        let set = public_setting_keys();
        assert_eq!(
            set.len(),
            PUBLIC_SETTING_KEYS.len(),
            "duplicate keys in the port"
        );
        assert!(
            PUBLIC_SETTING_KEYS.windows(2).all(|w| w[0] < w[1]),
            "PUBLIC_SETTING_KEYS must be sorted"
        );
    }

    #[test]
    fn contains_known_public_keys() {
        for key in [
            "themeMode",
            "pureBlack",
            "desktopOnboardingComplete",
            "contentLanguage",
        ] {
            assert!(is_public_setting_key(key), "missing public key {key}");
        }
        assert!(
            !is_public_setting_key("innerTubeCookie"),
            "innerTubeCookie is a secret key and must not be public"
        );
    }

    #[test]
    fn has_at_least_200_keys() {
        assert!(
            PUBLIC_SETTING_KEYS.len() >= 200,
            "only {} public keys ported",
            PUBLIC_SETTING_KEYS.len()
        );
    }

    #[test]
    fn no_overlap_with_secret_keys() {
        let public = public_setting_keys();
        for key in SECRET_SETTING_KEYS {
            assert!(!public.contains(key), "secret key {key} must not be public");
            assert!(
                !is_public_setting_key(key),
                "secret key {key} must not be public"
            );
        }
    }
}
