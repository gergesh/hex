//! The choices behind Labs switches that pick one of a few values, each
//! saved as its snake_case name.

use serde::{Deserialize, Serialize};

/// How the Caps Lock light shows while a capture records (Labs › Caps Lock
/// dictation, macOS).
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CapsLockLight {
    /// On for the whole recording.
    #[default]
    Steady,
    /// On and off every 700 ms while recording, slower than the
    /// transcribing blink.
    SlowBlink,
}

impl CapsLockLight {
    /// Every choice, in the order the window shows them.
    pub const ALL: [Self; 2] = [Self::Steady, Self::SlowBlink];

    /// The English label the window shows.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Steady => "Steady",
            Self::SlowBlink => "Slow blink",
        }
    }
}

/// How a normal dictation's text is written (Labs › Dictation style): the
/// iPhone app's four styles. Every choice is punctuation and case rules
/// only, with no model.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DictationStyle {
    /// Full sentences: fillers trimmed, each sentence capitalized and
    /// ended, and informal English contractions written out.
    #[default]
    Polished,
    /// Texting: sentences may start lowercase, "I" is "i", an opening
    /// interjection loses its comma, and a short message its final period.
    Casual,
    /// Concise lines, with a list when several items are said.
    Notes,
    /// Exactly as the speech model wrote it.
    Verbatim,
}

impl DictationStyle {
    /// Every choice, in the order the window shows them.
    pub const ALL: [Self; 4] = [Self::Polished, Self::Casual, Self::Notes, Self::Verbatim];

    /// The English label the window shows.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Polished => "Polished",
            Self::Casual => "Casual",
            Self::Notes => "Notes",
            Self::Verbatim => "Verbatim",
        }
    }

    /// What the choice does, in one line under the label.
    pub const fn hint(self) -> &'static str {
        match self {
            Self::Polished => "Full sentences, fillers trimmed",
            Self::Casual => "Texting: lowercase start, no final period",
            Self::Notes => "Short lines, a list for several items",
            Self::Verbatim => "Exact words from the model",
        }
    }
}

/// What a finished meeting's WAV tracks become (Labs › Compress meeting
/// audio, #2886). FLAC keeps every sample at 16 bits; Opus is lossy and
/// several times smaller again.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MeetingAudioFormat {
    /// 16-bit FLAC: about a fifth of the WAV, the same transcript.
    #[default]
    Flac,
    /// Ogg Opus at 32 kb/s: about a twentieth of the WAV.
    #[serde(rename = "opus_32")]
    Opus32,
    /// Ogg Opus at 24 kb/s: about a twenty-fifth of the WAV.
    #[serde(rename = "opus_24")]
    Opus24,
}

impl MeetingAudioFormat {
    /// Every choice, in the order the window shows them.
    pub const ALL: [Self; 3] = [Self::Flac, Self::Opus32, Self::Opus24];

    /// The English label the window shows.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Flac => "FLAC",
            Self::Opus32 => "Opus 32 kb/s",
            Self::Opus24 => "Opus 24 kb/s",
        }
    }
}

/// The main window's appearance: the OS's, or one forced on it (Labs ›
/// Appearance).
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AppearanceTheme {
    /// Follow the OS.
    #[default]
    System,
    /// Always light, whatever the OS shows.
    Light,
    /// Always dark, whatever the OS shows.
    Dark,
}

impl AppearanceTheme {
    /// Every choice, in the order the window shows them.
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    /// The English label the window shows.
    pub const fn name(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light mode",
            Self::Dark => "Dark mode",
        }
    }
}
