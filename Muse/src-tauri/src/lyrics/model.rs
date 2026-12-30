//! Lyrics wire types shared with the frontend (`src/lib/types/lyrics.ts`).

use serde::{Deserialize, Serialize};

/// One timed word or syllable inside a lyric line. `t` is start ms, `d` is optional duration ms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsWord {
    pub t: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d: Option<u64>,
    pub s: String,
}

/// One lyric line. `t` is milliseconds from the start of the track.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsLine {
    pub t: u64,
    pub s: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<Vec<LyricsWord>>,
    /// Optional vocal agent identifier (e.g. TTML `ttm:agent="v2"`) for duet alignment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

/// How good the result is. One field, not a `synced` bool plus a status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricsStatus {
    Synced,
    Plain,
    Missing,
}

impl LyricsStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Synced => "synced",
            Self::Plain => "plain",
            Self::Missing => "missing",
        }
    }

    pub fn from_str(raw: &str) -> Option<Self> {
        match raw {
            "synced" => Some(Self::Synced),
            "plain" => Some(Self::Plain),
            "missing" => Some(Self::Missing),
            _ => None,
        }
    }

    pub fn is_found(self) -> bool {
        !matches!(self, Self::Missing)
    }
}

impl Serialize for LyricsStatus {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// Why a lookup produced no lyrics. Informational for the UI; `status` drives behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    None,
    Network,
    NoSources,
    Off,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Network => "network",
            Self::NoSources => "noSources",
            Self::Off => "off",
        }
    }

    pub fn from_str(raw: &str) -> Option<Self> {
        match raw {
            "none" => Some(Self::None),
            "network" => Some(Self::Network),
            "noSources" => Some(Self::NoSources),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

impl Serialize for Reason {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// One `lyrics-updated` payload. Emitted once per completed request.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsDoc {
    pub track_id: i64,
    pub status: LyricsStatus,
    pub provider: Option<String>,
    pub provider_name: Option<String>,
    pub lines: Vec<LyricsLine>,
    pub reason: Reason,
}

/// One row of the Settings catalogue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// `false` renders the row disabled; no code path ever calls it.
    pub available: bool,
    pub default_enabled: bool,
    pub note: Option<&'static str>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_and_reason_round_trip_through_strings() {
        for status in [
            LyricsStatus::Synced,
            LyricsStatus::Plain,
            LyricsStatus::Missing,
        ] {
            assert_eq!(LyricsStatus::from_str(status.as_str()), Some(status));
        }
        for reason in [
            Reason::None,
            Reason::Network,
            Reason::NoSources,
            Reason::Off,
        ] {
            assert_eq!(Reason::from_str(reason.as_str()), Some(reason));
        }
        assert_eq!(LyricsStatus::from_str("nope"), None);
    }

    #[test]
    fn reason_serializes_as_camel_case_for_the_frontend() {
        assert_eq!(
            serde_json::to_string(&Reason::NoSources).unwrap(),
            "\"noSources\""
        );
        assert_eq!(
            serde_json::to_string(&Reason::Network).unwrap(),
            "\"network\""
        );
        assert_eq!(
            serde_json::to_string(&LyricsStatus::Synced).unwrap(),
            "\"synced\""
        );
    }
}
