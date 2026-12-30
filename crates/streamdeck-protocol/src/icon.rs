//! Named icon vocabulary shared by the server catalog, portable profiles, and
//! the TypeScript UI. Using an enum (rather than an arbitrary URL or glyph)
//! keeps profiles portable and makes icon rendering an exhaustive match.

use serde::{Deserialize, Serialize};

/// Icon identifier understood by every client build.
///
/// The frontend maps each variant to an inline SVG. Adding a variant is a
/// protocol-visible change and requires bumping the profile schema version when
/// old clients must understand it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IconName {
    /// Fallback / generic command.
    #[default]
    Command,
    /// Microphone on.
    Mic,
    /// Microphone muted.
    MicOff,
    /// Start recording.
    Record,
    /// Stop playback or recording.
    Stop,
    /// Play.
    Play,
    /// Pause.
    Pause,
    /// Next track or slide.
    SkipForward,
    /// Previous track or slide.
    SkipBack,
    /// Increase volume.
    VolumeUp,
    /// Decrease volume.
    VolumeDown,
    /// Mute audio.
    VolumeMute,
    /// Camera / webcam.
    Camera,
    /// Display / monitor.
    Monitor,
    /// Terminal / command line.
    Terminal,
    /// Text file or document.
    FileText,
    /// Folder.
    Folder,
    /// Settings / configuration.
    Settings,
    /// Power / shutdown.
    Power,
    /// Refresh / reload.
    Refresh,
    /// Scissors / cut.
    Scissors,
    /// Save.
    Save,
    /// Send / submit.
    Send,
    /// Link / URL.
    Link,
    /// Keyboard shortcut.
    Keyboard,
    /// Mouse action.
    Mouse,
    /// Light / lamp.
    Lightbulb,
    /// Favorite / marker.
    Star,
    /// Layout / grid.
    LayoutGrid,
    /// Tools / maintenance.
    Wrench,
    /// Visible.
    Eye,
    /// Hidden.
    EyeOff,
    /// Notification / bell.
    Bell,
    /// Music.
    Music,
    /// Clipboard / paste.
    Clipboard,
    /// Locked.
    Lock,
    /// Unlocked.
    Unlock,
    /// Warning.
    AlertTriangle,
    /// Quick action / automation.
    Zap,
    /// Browser / network.
    Globe,
    /// Fader controller (vertical slider).
    Fader,
}

impl IconName {
    /// Every icon in the vocabulary, in a stable order for pickers and tests.
    pub const ALL: [Self; 41] = [
        Self::Command,
        Self::Mic,
        Self::MicOff,
        Self::Record,
        Self::Stop,
        Self::Play,
        Self::Pause,
        Self::SkipForward,
        Self::SkipBack,
        Self::VolumeUp,
        Self::VolumeDown,
        Self::VolumeMute,
        Self::Camera,
        Self::Monitor,
        Self::Terminal,
        Self::FileText,
        Self::Folder,
        Self::Settings,
        Self::Power,
        Self::Refresh,
        Self::Scissors,
        Self::Save,
        Self::Send,
        Self::Link,
        Self::Keyboard,
        Self::Mouse,
        Self::Lightbulb,
        Self::Star,
        Self::LayoutGrid,
        Self::Wrench,
        Self::Eye,
        Self::EyeOff,
        Self::Bell,
        Self::Music,
        Self::Clipboard,
        Self::Lock,
        Self::Unlock,
        Self::AlertTriangle,
        Self::Zap,
        Self::Globe,
        Self::Fader,
    ];
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn icon_serde_uses_kebab_case_and_round_trips() {
        let names: Vec<String> = IconName::ALL
            .iter()
            .map(|icon| serde_json::to_string(icon).expect("serialize icon"))
            .collect();
        assert!(names.contains(&"\"mic-off\"".to_owned()));
        assert!(names.contains(&"\"alert-triangle\"".to_owned()));
        for json in names {
            let icon: IconName = serde_json::from_str(&json).expect("deserialize icon");
            let again = serde_json::to_string(&icon).expect("serialize icon");
            assert_eq!(json, again);
        }
    }

    #[test]
    fn icon_all_contains_no_duplicates() {
        let mut seen = std::collections::HashSet::new();
        for icon in IconName::ALL {
            assert!(seen.insert(icon), "duplicate icon in ALL: {icon:?}");
        }
    }

    #[test]
    fn unknown_icon_is_rejected() {
        assert!(serde_json::from_str::<IconName>("\"rocket\"").is_err());
    }
}
