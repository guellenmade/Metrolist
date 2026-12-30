//! Setting key registries ported from the Kotlin original.
//!
//! [`secret_settings_keys`] ports `secureSettingsKeys` from
//! `SecureSettingsKeys.kt` (including the constant values resolved from
//! `PreferenceKeys.kt`). These keys must never be written to the public
//! `settings.properties`; they are routed to the platform secret store
//! (DPAPI on Windows, libsecret on Linux — not yet implemented).

use std::collections::HashSet;
use std::sync::OnceLock;

/// The 31 secret setting keys of the original (`secureSettingsKeys`).
pub const SECRET_SETTING_KEYS: [&str; 31] = [
    "discordPendingAuthSession",
    "innerTubeCookie",
    "visitorData",
    "dataSyncId",
    "delegatedSessionId",
    "delegatedSessionDataSyncId",
    "innerTubeAuthUser",
    "lastFmSession",
    "listenBrainzToken",
    "sonosphereToken",
    "tealAppPassword",
    "lyricsAiApiKey",
    "lyricsAiApiKeys",
    "lyricsOpenRouterOAuthKey",
    "lyricsOpenRouterOAuthSession",
    "lyricsDeepLApiKey",
    "accountName",
    "accountEmail",
    "accountChannelHandle",
    "accountThumbnail",
    "discordAccessToken",
    "discordRefreshToken",
    "listenTogetherDesktopSession",
    "listenTogetherServerUrl",
    "listenTogetherCustomServers",
    "listenTogetherServerMetadata",
    "deviceConnectPairedDevices",
    "remoteApiClients",
    "listenTogetherPairedRoomCode",
    "spotifySession",
    "sendspinCredentials",
];

/// Returns the secret key set (cached).
pub fn secret_settings_keys() -> &'static HashSet<String> {
    static KEYS: OnceLock<HashSet<String>> = OnceLock::new();
    KEYS.get_or_init(|| SECRET_SETTING_KEYS.iter().map(|k| k.to_string()).collect())
}

/// Whether a key is a secret key that must be routed to the secret store.
pub fn is_secret_key(key: &str) -> bool {
    secret_settings_keys().contains(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ports_all_31_secret_keys_without_duplicates() {
        assert_eq!(SECRET_SETTING_KEYS.len(), 31);
        let set = secret_settings_keys();
        assert_eq!(set.len(), 31, "duplicate keys in the port");
    }

    #[test]
    fn contains_the_documented_credential_keys() {
        for key in [
            "innerTubeCookie",
            "visitorData",
            "dataSyncId",
            "lastFmSession",
            "listenBrainzToken",
            "discordAccessToken",
            "discordRefreshToken",
            "spotifySession",
            "sendspinCredentials",
            "remoteApiClients",
            "deviceConnectPairedDevices",
            "listenTogetherDesktopSession",
            "delegatedSessionId",
            "delegatedSessionDataSyncId",
            "tealAppPassword",
            "sonosphereToken",
        ] {
            assert!(is_secret_key(key), "missing secret key {key}");
        }
    }

    #[test]
    fn public_keys_are_not_secret() {
        for key in [
            "themeMode",
            "pureBlack",
            "contentLanguage",
            "desktopOnboardingComplete",
        ] {
            assert!(!is_secret_key(key), "{key} must not be secret");
        }
    }
}
