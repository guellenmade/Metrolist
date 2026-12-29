//! Core domain model types.
//!
//! Draft surface, aligned with the Kotlin `shared/model` package during the
//! inventory phase. Only unambiguous music-domain concepts live here.

/// A single track as shown in lists, the player and the queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// Stable identifier (e.g. the YouTube video id in the original app).
    pub id: String,
    pub title: String,
    /// Display names of the performing artists, in order.
    pub artists: Vec<String>,
    pub album: Option<String>,
    /// Duration in whole seconds; `None` for live streams without a fixed length.
    pub duration_secs: Option<u64>,
    /// URL of the artwork image, if any.
    pub artwork_url: Option<String>,
}

impl Track {
    /// Formats the duration as `m:ss` or `h:mm:ss`.
    /// Returns `None` when the track has no fixed duration (live stream).
    pub fn formatted_duration(&self) -> Option<String> {
        let total = self.duration_secs?;
        let hours = total / 3600;
        let minutes = (total % 3600) / 60;
        let seconds = total % 60;
        Some(if hours > 0 {
            format!("{hours}:{:02}:{:02}", minutes, seconds)
        } else {
            format!("{minutes}:{:02}", seconds)
        })
    }
}

/// Repeat mode of the player queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

/// High-level player status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayerStatus {
    #[default]
    Stopped,
    Playing,
    Paused,
    Buffering,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(duration_secs: Option<u64>) -> Track {
        Track {
            id: "dQw4w9WgXcQ".to_string(),
            title: "Example".to_string(),
            artists: vec!["Artist".to_string()],
            album: Some("Album".to_string()),
            duration_secs,
            artwork_url: None,
        }
    }

    #[test]
    fn formats_minutes_and_seconds() {
        assert_eq!(
            track(Some(83)).formatted_duration().as_deref(),
            Some("1:23")
        );
        assert_eq!(track(Some(0)).formatted_duration().as_deref(), Some("0:00"));
    }

    #[test]
    fn formats_hours() {
        assert_eq!(
            track(Some(3661)).formatted_duration().as_deref(),
            Some("1:01:01")
        );
    }

    #[test]
    fn live_stream_has_no_duration() {
        assert_eq!(track(None).formatted_duration(), None);
    }

    #[test]
    fn repeat_mode_defaults_to_off() {
        assert_eq!(RepeatMode::default(), RepeatMode::Off);
    }
}
