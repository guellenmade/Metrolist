//! Platform directory resolution compatible with the Kotlin original.
//!
//! The original resolves all desktop paths through `XdgUtils` (XDG Base
//! Directory spec) on both Linux and Windows — Windows defaults are
//! `%USERPROFILE%\.config`, `%USERPROFILE%\.local\state`, … (see
//! `docs/desktop.md` of the original), **not** `%LOCALAPPDATA%`.
//! Documented exceptions that use `%LOCALAPPDATA%/Metrolist` (WebView2
//! profile, browser cookie reading, animated artwork cache fallback) are
//! out of scope for this module.
//!
//! Portable mode: when a `portable.txt` file exists next to the launcher,
//! all homes are rebased to `.metrolist/{config,data,state,cache}` next to
//! the launcher (`PortableMode.kt` of the original).

use std::path::{Path, PathBuf};

/// XDG base directories for one user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseDirs {
    pub config_home: PathBuf,
    pub state_home: PathBuf,
    pub data_home: PathBuf,
    pub cache_home: PathBuf,
}

impl BaseDirs {
    /// Resolves the base directories from explicit inputs.
    ///
    /// `xdg_*` are the raw environment values (`None` when unset/empty),
    /// `home` is the user home directory. Empty environment values are
    /// treated as unset, matching the XDG spec and the original.
    pub fn resolve(
        xdg_config_home: Option<&str>,
        xdg_state_home: Option<&str>,
        xdg_data_home: Option<&str>,
        xdg_cache_home: Option<&str>,
        home: &Path,
    ) -> Self {
        fn env_or(value: Option<&str>, default: PathBuf) -> PathBuf {
            match value {
                Some(v) if !v.is_empty() => PathBuf::from(v),
                _ => default,
            }
        }
        Self {
            config_home: env_or(xdg_config_home, home.join(".config")),
            state_home: env_or(xdg_state_home, home.join(".local").join("state")),
            data_home: env_or(xdg_data_home, home.join(".local").join("share")),
            cache_home: env_or(xdg_cache_home, home.join(".cache")),
        }
    }

    /// Resolves from the process environment.
    ///
    /// Home comes from `HOME` on Unix and `USERPROFILE` on Windows.
    pub fn from_env() -> Self {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let get = |key: &str| std::env::var(key).ok();
        Self::resolve(
            get("XDG_CONFIG_HOME").as_deref(),
            get("XDG_STATE_HOME").as_deref(),
            get("XDG_DATA_HOME").as_deref(),
            get("XDG_CACHE_HOME").as_deref(),
            &home,
        )
    }

    /// Portable-mode base directories next to the launcher directory.
    ///
    /// Mirrors `PortableMode.kt`: a `.metrolist` directory with the four
    /// subdirectories `config`, `data`, `state`, `cache`.
    pub fn portable(launcher_dir: &Path) -> Self {
        let root = launcher_dir.join(".metrolist");
        Self {
            config_home: root.join("config"),
            state_home: root.join("state"),
            data_home: root.join("data"),
            cache_home: root.join("cache"),
        }
    }
}

/// All application file locations derived from the base directories.
///
/// Paths match the original exactly (see `docs/inventory/desktop.md`):
/// settings, secrets, database, downloads, song cache, logs, single-instance
/// lock and automatic backups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub settings_file: PathBuf,
    pub settings_blobs_dir: PathBuf,
    pub secrets_file: PathBuf,
    pub database_file: PathBuf,
    pub downloads_dir: PathBuf,
    pub song_cache_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub single_instance_lock: PathBuf,
    pub automatic_backups_dir: PathBuf,
    pub pending_restore_dir: PathBuf,
}

impl AppPaths {
    pub fn from_base(base: &BaseDirs) -> Self {
        let config = base.config_home.join("metrolist");
        let state = base.state_home.join("metrolist");
        let data = base.data_home.join("metrolist");
        Self {
            settings_file: config.join("settings.properties"),
            settings_blobs_dir: config.join("settings-blobs"),
            secrets_file: state.join("secrets.properties"),
            database_file: data.join("metrolist.db"),
            downloads_dir: data.join("downloads"),
            song_cache_dir: base.cache_home.join("metrolist"),
            logs_dir: state.join("logs"),
            single_instance_lock: state.join("metrolist.lock"),
            automatic_backups_dir: data.join("automatic-backups"),
            pending_restore_dir: state.join("pending-restore"),
        }
    }

    pub fn from_env() -> Self {
        Self::from_base(&BaseDirs::from_env())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> PathBuf {
        PathBuf::from("/home/testuser")
    }

    #[test]
    fn xdg_defaults_when_unset() {
        let base = BaseDirs::resolve(None, None, None, None, &home());
        assert_eq!(base.config_home, PathBuf::from("/home/testuser/.config"));
        assert_eq!(
            base.state_home,
            PathBuf::from("/home/testuser/.local/state")
        );
        assert_eq!(base.data_home, PathBuf::from("/home/testuser/.local/share"));
        assert_eq!(base.cache_home, PathBuf::from("/home/testuser/.cache"));
    }

    #[test]
    fn xdg_env_values_win() {
        let base = BaseDirs::resolve(
            Some("/tmp/cfg"),
            Some("/tmp/state"),
            Some("/tmp/data"),
            Some("/tmp/cache"),
            &home(),
        );
        assert_eq!(base.config_home, PathBuf::from("/tmp/cfg"));
        assert_eq!(base.state_home, PathBuf::from("/tmp/state"));
        assert_eq!(base.data_home, PathBuf::from("/tmp/data"));
        assert_eq!(base.cache_home, PathBuf::from("/tmp/cache"));
    }

    #[test]
    fn empty_env_values_are_treated_as_unset() {
        let base = BaseDirs::resolve(Some(""), Some(""), None, Some(""), &home());
        assert_eq!(base.config_home, PathBuf::from("/home/testuser/.config"));
        assert_eq!(
            base.state_home,
            PathBuf::from("/home/testuser/.local/state")
        );
    }

    #[test]
    fn windows_style_home_defaults() {
        // The original uses the same XDG scheme on Windows with
        // %USERPROFILE% as home (docs/desktop.md), not %LOCALAPPDATA%.
        let win_home = PathBuf::from(r"C:\Users\testuser");
        let base = BaseDirs::resolve(None, None, None, None, &win_home);
        assert_eq!(base.config_home, win_home.join(".config"));
        assert_eq!(base.data_home, win_home.join(".local").join("share"));
    }

    #[test]
    fn portable_mode_rebases_all_homes() {
        let launcher = PathBuf::from("/opt/metrolist");
        let base = BaseDirs::portable(&launcher);
        assert_eq!(
            base.config_home,
            PathBuf::from("/opt/metrolist/.metrolist/config")
        );
        assert_eq!(
            base.data_home,
            PathBuf::from("/opt/metrolist/.metrolist/data")
        );
        assert_eq!(
            base.state_home,
            PathBuf::from("/opt/metrolist/.metrolist/state")
        );
        assert_eq!(
            base.cache_home,
            PathBuf::from("/opt/metrolist/.metrolist/cache")
        );
    }

    #[test]
    fn app_paths_match_original() {
        let base = BaseDirs::resolve(None, None, None, None, &home());
        let paths = AppPaths::from_base(&base);
        assert_eq!(
            paths.settings_file,
            PathBuf::from("/home/testuser/.config/metrolist/settings.properties")
        );
        assert_eq!(
            paths.settings_blobs_dir,
            PathBuf::from("/home/testuser/.config/metrolist/settings-blobs")
        );
        assert_eq!(
            paths.secrets_file,
            PathBuf::from("/home/testuser/.local/state/metrolist/secrets.properties")
        );
        assert_eq!(
            paths.database_file,
            PathBuf::from("/home/testuser/.local/share/metrolist/metrolist.db")
        );
        assert_eq!(
            paths.downloads_dir,
            PathBuf::from("/home/testuser/.local/share/metrolist/downloads")
        );
        assert_eq!(
            paths.song_cache_dir,
            PathBuf::from("/home/testuser/.cache/metrolist")
        );
        assert_eq!(
            paths.logs_dir,
            PathBuf::from("/home/testuser/.local/state/metrolist/logs")
        );
        assert_eq!(
            paths.single_instance_lock,
            PathBuf::from("/home/testuser/.local/state/metrolist/metrolist.lock")
        );
        assert_eq!(
            paths.automatic_backups_dir,
            PathBuf::from("/home/testuser/.local/share/metrolist/automatic-backups")
        );
        assert_eq!(
            paths.pending_restore_dir,
            PathBuf::from("/home/testuser/.local/state/metrolist/pending-restore")
        );
    }
}
