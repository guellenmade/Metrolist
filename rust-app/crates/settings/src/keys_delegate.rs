//! Delegate-derived setting key registry ported from the Kotlin original.
//!
//! [`DELEGATE_SETTING_KEYS`] ports the storage keys of the `by preference` /
//! `by blobPreference` property delegates in `Settings.kt`. The original
//! derives the key as `key ?: property.name`: a delegate without an explicit
//! key stores under its property name, a delegate with an explicit key (a
//! `PreferenceKeys.kt` constant or a string literal) stores under that key.
//! All 465 delegate call sites were extracted (254 explicit constants, 210
//! property-name keys — including one explicit `null` key — and 1 string
//! literal); this list keeps only the keys that are neither secret
//! ([`crate::keys::SECRET_SETTING_KEYS`]) nor already ported in
//! [`crate::keys_public::PUBLIC_SETTING_KEYS`].

/// The delegate-derived setting keys of the original that are not already
/// covered by [`crate::keys_public::PUBLIC_SETTING_KEYS`]: sorted, without
/// duplicates and without the secret keys from
/// [`crate::keys::SECRET_SETTING_KEYS`].
pub const DELEGATE_SETTING_KEYS: &[&str] = &[
    "animatedGradient",
    "appFont",
    "appLayout",
    "artistBannerSource",
    "artistCustomBannersJson",
    "artistIconSource",
    "audioCacheLocation",
    "audioNormalization",
    "audioQuality",
    "autoDownloadOnLike",
    "autoDownloadSavedCollections",
    "autoLoadMore",
    "autoSkipNextOnError",
    "blockScreenshots",
    "blockedArtistIds",
    "blockedArtistsJson",
    "blockedSongIds",
    "blockedSongsJson",
    "cachedAvailableUpdateJson",
    "cachedUpdateReleasesJson",
    "checkForUpdates",
    "contentCountry",
    "corruptPendingScrobblesJson",
    "cropAlbumArt",
    "crossfadeDuration",
    "crossfadeEnabled",
    "crossfadeGapless",
    "customDownloadPath",
    "desktopOnboardingInitialized",
    "desktopPendingOnboardingSentryConsent",
    "desktopTrayToggleOnClick",
    "deviceConnectDeviceId",
    "deviceConnectDeviceName",
    "deviceConnectEnabled",
    "disableLoadMoreWhenRepeatAll",
    "disableWaylandScaleFix",
    "discordActivityName",
    "discordActivityType",
    "discordAdvancedMode",
    "discordAvatar",
    "discordButton1Enabled",
    "discordButton1Text",
    "discordButton1Url",
    "discordButton2Enabled",
    "discordButton2Text",
    "discordButton2Url",
    "discordClientUuid",
    "discordDetailsTemplate",
    "discordDeviceVendorId",
    "discordExpiresAt",
    "discordName",
    "discordRpcShowArtistIcon",
    "discordStateTemplate",
    "discordUsername",
    "dislikedSongIds",
    "downloadLocation",
    "dynamicTheme",
    "enableAnimatedCovers",
    "enableDiscordIntegration",
    "enableLogging",
    "enableSystemWindowFrame",
    "floatingSearch",
    "hiddenLibraryPlaylistsJson",
    "hideExplicit",
    "hidePodcasts",
    "hideVideoSongs",
    "historyDuration",
    "homeSectionVisibility",
    "immersivePlayer",
    "installedNightlyDigest",
    "isExpanded",
    "isQueueLocked",
    "keepScreenOnMode",
    "lastFmActivityEnabled",
    "lastFmDelayPercent",
    "lastFmEnabled",
    "lastFmMaxDelay",
    "lastFmMinDuration",
    "lastFmSessionExpired",
    "lastFmUseNowPlaying",
    "lastFmUsername",
    "lastHomePageJson",
    "lastNotifiedUpdateVersion",
    "lastResolvedContentCountry",
    "lastResolvedContentLanguage",
    "lastRunAppVersion",
    "lastUpdateCheckAttemptTimestamp",
    "lastUpdateCheckTimestamp",
    "launchesSinceUpdatePrompt",
    "libraryContentSort",
    "libraryFilter",
    "libraryGridView",
    "libraryViewType",
    "likedSongIds",
    "likedSongsJson",
    "listenBrainzEnabled",
    "listenBrainzUseNowPlaying",
    "listenBrainzUsername",
    "listenTogetherAutoApproveJoinRequests",
    "listenTogetherAutoApproveSongSuggestions",
    "listenTogetherBlockedUsers",
    "listenTogetherSyncHostVolume",
    "listenTogetherUsername",
    "lyricsAiActivationMode",
    "lyricsAiBaseUrl",
    "lyricsAiModel",
    "lyricsAiProvider",
    "lyricsAiSystemPrompt",
    "lyricsAiTargetLanguage",
    "lyricsAiTranslationEnabled",
    "lyricsAiTranslationMode",
    "lyricsAnimationStyle",
    "lyricsAutoScroll",
    "lyricsClickToSeek",
    "lyricsDeepLFormality",
    "lyricsEnabledProviders",
    "lyricsHideStatusBarInFullscreen",
    "lyricsLineSpacing",
    "lyricsProviderOrder",
    "lyricsRomanizationEnabled",
    "lyricsRomanizeAsMain",
    "lyricsRomanizeCyrillicByLine",
    "lyricsRomanizeLanguages",
    "lyricsShowTranslations",
    "lyricsSyllableRomanizationEnabled",
    "lyricsTextPosition",
    "lyricsTextSize",
    "macDefaultFrameApplied",
    "materialYouEnabled",
    "maxImageCacheSize",
    "maxSongCacheSize",
    "miniPlayerBackgroundStyle",
    "miniPlayerType",
    "minimizeToTrayOnClose",
    "miniplayerFocusMode",
    "pauseListenHistory",
    "pauseSearchHistory",
    "pendingScrobblesJson",
    "pendingUpdateReleaseJson",
    "persistentQueue",
    "persistentShuffleAcrossQueues",
    "playerBackgroundStyle",
    "playerCanvasEnabled",
    "playerConfigRemoteFetchedAt",
    "playerConfigRemoteJson",
    "playerThumbnailStyle",
    "playerType",
    "playlistSongSort",
    "playlistSongSortDirection",
    "preventDuplicateTracksInQueue",
    "previousVolume",
    "queueYouTubeHistoryWhenOffline",
    "rememberShuffleAndRepeat",
    "respectAgentPositioning",
    "savedHeight",
    "savedWidth",
    "searchHistory",
    "seekExtraSeconds",
    "selectedThemeColor",
    "showCachedPlaylist",
    "showDownloadedPlaylist",
    "showLikedPlaylist",
    "showMiniplayer",
    "showTopPlaylist",
    "showUploadedPlaylist",
    "shuffleEnabled",
    "sidebarNavItems",
    "skipSilence",
    "skipSilenceInstant",
    "sliderStyle",
    "songCacheEnabled",
    "stopMusicOnTaskClear",
    "subtitleTextSize",
    "swapPlayerControls",
    "swipeSensitivity",
    "swipeThumbnail",
    "systemInDarkTheme",
    "themePaletteStyle",
    "updateCacheSource",
    "updateChannel",
    "updateNotifications",
    "updatePromptVersion",
    "useRoundedRectPlayButton",
    "visibleAutoPlaylists",
    "volume",
    "waylandDefaultFrameApplied",
    "ytmSync",
];

/// Whether a key is a delegate-derived setting key of the original.
pub fn is_delegate_setting_key(key: &str) -> bool {
    DELEGATE_SETTING_KEYS.contains(&key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::SECRET_SETTING_KEYS;
    use crate::keys_public::PUBLIC_SETTING_KEYS;
    use std::collections::HashSet;

    #[test]
    fn no_duplicates_and_sorted() {
        let set: HashSet<&str> = DELEGATE_SETTING_KEYS.iter().copied().collect();
        assert_eq!(
            set.len(),
            DELEGATE_SETTING_KEYS.len(),
            "duplicate keys in the port"
        );
        assert!(
            DELEGATE_SETTING_KEYS.windows(2).all(|w| w[0] < w[1]),
            "DELEGATE_SETTING_KEYS must be sorted"
        );
    }

    #[test]
    fn no_overlap_with_secret_keys() {
        for key in SECRET_SETTING_KEYS {
            assert!(
                !is_delegate_setting_key(key),
                "secret key {key} must not be a delegate key"
            );
        }
    }

    #[test]
    fn no_overlap_with_public_keys() {
        for &key in PUBLIC_SETTING_KEYS {
            assert!(
                !is_delegate_setting_key(key),
                "key {key} is already in PUBLIC_SETTING_KEYS"
            );
        }
    }

    #[test]
    fn contains_spot_checks() {
        for key in [
            "appLayout",
            "contentCountry",
            "savedWidth",
            "savedHeight",
            "lastHomePageJson",
            "libraryFilter",
        ] {
            assert!(is_delegate_setting_key(key), "missing delegate key {key}");
        }
    }
}
