//! YouTube Music plain-text lyrics via InnerTube (unofficial, ADR-013, opt-in).
//!
//! A local file has no `videoId`, so this searches by title + artist, picks the
//! best song result, then walks `next` → lyrics tab → `browse`. Plain text only.

use std::time::Instant;

use serde_json::{Value, json};

use super::model::{LyricsLine, LyricsStatus};
use super::parse::parse_plain;
use super::sources::{Fetched, Miss, Parsed, Query, client, titles_match};

const CLIENT_VERSION: &str = "1.20251215.03.00";

fn context() -> Value {
    json!({
        "client": {
            "clientName": "WEB_REMIX",
            "clientVersion": CLIENT_VERSION,
            "hl": "en"
        }
    })
}

fn post(endpoint: &str, body: Value, deadline: Instant) -> Result<Value, Miss> {
    if Instant::now() >= deadline {
        return Err(Miss::Unreachable);
    }
    let url = format!("https://music.youtube.com/youtubei/v1/{endpoint}?prettyPrint=false");
    let response = client()
        .post(url)
        .header("Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .json(&body)
        .send()
        .map_err(|_| Miss::Unreachable)?;
    if !response.status().is_success() {
        return Err(Miss::Answered);
    }
    response.json().map_err(|_| Miss::Answered)
}

/// Visit every object/array node depth-first.
fn walk<'a>(node: &'a Value, visit: &mut impl FnMut(&'a Value)) {
    visit(node);
    match node {
        Value::Object(map) => {
            for child in map.values() {
                walk(child, visit);
            }
        }
        Value::Array(items) => {
            for child in items {
                walk(child, visit);
            }
        }
        _ => {}
    }
}

fn runs_text(runs: Option<&Value>) -> String {
    runs.and_then(|r| r.as_array())
        .map(|runs| {
            runs.iter()
                .filter_map(|r| r.get("text").and_then(Value::as_str))
                .collect::<String>()
        })
        .unwrap_or_default()
}

/// First song result whose title matches the core and whose artist column
/// (e.g. `"Song • The Weeknd"`) names the query artist, when one is known.
pub fn pick_video_id(search: &Value, title: &str, artist: Option<&str>) -> Option<String> {
    let needle = artist
        .map(|a| a.trim().to_lowercase())
        .filter(|a| !a.is_empty());
    let mut hits = Vec::new();
    walk(search, &mut |node| {
        let Some(renderer) = node.get("musicResponsiveListItemRenderer") else {
            return;
        };
        let Some(video_id) = renderer
            .get("playlistItemData")
            .and_then(|d| d.get("videoId"))
            .and_then(Value::as_str)
        else {
            return;
        };
        let columns = renderer.get("flexColumns").and_then(Value::as_array);
        let title_text = column_text(columns, 0);
        if !titles_match(title, &title_text) {
            return;
        }
        if let Some(needle) = &needle {
            let artist_text = column_text(columns, 1).to_lowercase();
            if !artist_text.contains(needle.as_str()) {
                return;
            }
        }
        hits.push(video_id.to_string());
    });
    hits.into_iter().next()
}

/// Text of one `musicResponsiveListItemFlexColumnRenderer` column.
fn column_text(columns: Option<&Vec<Value>>, index: usize) -> String {
    columns
        .and_then(|c| c.get(index))
        .and_then(|c| c.get("musicResponsiveListItemFlexColumnRenderer"))
        .and_then(|c| c.get("text"))
        .and_then(|t| t.get("runs"))
        .and_then(Value::as_array)
        .map(|runs| {
            runs.iter()
                .filter_map(|r| r.get("text").and_then(Value::as_str))
                .collect::<String>()
        })
        .unwrap_or_default()
}

/// `browseId` of the lyrics tab (`MUSIC_PAGE_TYPE_TRACK_LYRICS`).
pub fn lyrics_browse_id(next: &Value) -> Option<String> {
    let mut found = None;
    walk(next, &mut |node| {
        if found.is_some() {
            return;
        }
        let Some(endpoint) = node.get("browseEndpoint") else {
            return;
        };
        let page_type = endpoint
            .get("browseEndpointContextSupportedConfigs")
            .and_then(|c| c.get("browseEndpointContextMusicConfig"))
            .and_then(|c| c.get("pageType"))
            .and_then(Value::as_str);
        if page_type == Some("MUSIC_PAGE_TYPE_TRACK_LYRICS")
            && let Some(id) = endpoint.get("browseId").and_then(Value::as_str)
        {
            found = Some(id.to_string());
        }
    });
    found
}

/// Lines from the lyrics shelf's description runs.
pub fn parse_browse(browse: &Value) -> Vec<LyricsLine> {
    let mut lines = Vec::new();
    walk(browse, &mut |node| {
        if !lines.is_empty() {
            return;
        }
        let Some(shelf) = node.get("musicDescriptionShelfRenderer") else {
            return;
        };
        let text = runs_text(shelf.get("description").and_then(|d| d.get("runs")));
        lines = parse_plain(&text);
    });
    lines
}

pub fn fetch(query: &Query, deadline: Instant) -> Fetched {
    let term = match &query.artist {
        Some(artist) if !artist.is_empty() => format!("{} {}", query.title, artist),
        _ => query.title.clone(),
    };
    let search = post(
        "search",
        json!({ "context": context(), "query": term }),
        deadline,
    )?;
    let video_id =
        pick_video_id(&search, &query.title, query.artist.as_deref()).ok_or(Miss::Answered)?;
    let next = post(
        "next",
        json!({ "context": context(), "videoId": video_id }),
        deadline,
    )?;
    let browse_id = lyrics_browse_id(&next).ok_or(Miss::Answered)?;
    let browse = post(
        "browse",
        json!({ "context": context(), "browseId": browse_id }),
        deadline,
    )?;
    let lines = parse_browse(&browse);
    if lines.is_empty() {
        return Err(Miss::Answered);
    }
    Ok(Parsed {
        status: LyricsStatus::Plain,
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH: &str = include_str!("../../tests/fixtures/lyrics/ytmusic_search.json");
    const NEXT: &str = include_str!("../../tests/fixtures/lyrics/ytmusic_next.json");
    const BROWSE: &str = include_str!("../../tests/fixtures/lyrics/ytmusic_browse.json");

    fn value(raw: &str) -> Value {
        serde_json::from_str(raw).unwrap()
    }

    #[test]
    fn picks_the_matching_song_result() {
        let picked = pick_video_id(&value(SEARCH), "Blinding Lights", Some("The Weeknd"));
        assert_eq!(picked.as_deref(), Some("4NRXx6U8ABQ"));
        assert!(pick_video_id(&value(SEARCH), "Nothing Alike", None).is_none());
        assert!(pick_video_id(&value(SEARCH), "Blinding Lights", Some("Adele")).is_none());
    }

    #[test]
    fn finds_the_lyrics_browse_id() {
        assert_eq!(
            lyrics_browse_id(&value(NEXT)).as_deref(),
            Some("MPLYt_6AEOVn4k62q")
        );
        assert!(lyrics_browse_id(&json!({})).is_none());
    }

    #[test]
    fn extracts_plain_lines_from_the_shelf() {
        let lines = parse_browse(&value(BROWSE));
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].s, "First synthetic line");
        assert!(lines.iter().all(|l| l.t == 0));
        assert!(parse_browse(&json!({})).is_empty());
    }
}
