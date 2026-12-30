//! Lyrics: selectable external sources, one normalized line model, local cache.
//!
//! Network work runs on a dedicated `spot-lyrics` thread; nothing here may block
//! the UI thread or the audio thread, and a dead provider must be invisible.

pub mod catalog;
pub mod model;
pub mod parse;
pub mod sources;
pub mod translate;
pub mod youtube;

use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

use crate::database::{Database, StoredLyrics, now_ms};
use crate::error::AppError;
use crate::lyrics::model::{LyricsDoc, LyricsStatus, Reason, SourceInfo};
use crate::lyrics::sources::{Parsed, Query};

pub const DAY_MS: i64 = 86_400_000;
pub const HOUR_MS: i64 = 3_600_000;
/// One lookup may spend at most this long across all sources.
const LOOKUP_BUDGET: Duration = Duration::from_secs(12);

/// One request from a WebView.
#[derive(Debug, Clone)]
pub struct Request {
    pub track_id: i64,
    pub sources: Vec<String>,
    pub allow_network: bool,
    pub refresh: bool,
    /// Metadata for tracks without a database row (e.g., streaming tracks).
    pub meta: Option<Query>,
}

/// Keep caller order, drop duplicates, unknown ids, and unavailable rows.
pub fn resolve_sources(ids: &[String]) -> Vec<&'static str> {
    let mut resolved: Vec<&'static str> = Vec::new();
    for id in ids {
        let Some(source) = catalog::by_id(id) else {
            continue;
        };
        if !source.available || resolved.contains(&source.id) {
            continue;
        }
        resolved.push(source.id);
    }
    resolved
}

/// Cache key: the resolved enabled ids, in order.
pub fn sources_key(ids: &[String]) -> String {
    resolve_sources(ids).join("|")
}

/// A cached row is reusable only for the same source list and within its retry
/// window. `refresh` bypasses the cache so the chain runs again ("Try again",
/// settings changes).
pub fn cache_hit(row: &StoredLyrics, key: &str, now: i64, refresh: bool) -> Option<LyricsDoc> {
    if refresh || row.sources_key != key || now >= row.retry_after {
        return None;
    }
    Some(doc_from_row(row))
}

fn doc_from_row(row: &StoredLyrics) -> LyricsDoc {
    LyricsDoc {
        track_id: 0,
        status: row.status,
        provider: row.provider.clone(),
        provider_name: row
            .provider
            .as_deref()
            .and_then(catalog::by_id)
            .map(|source| source.name.to_string()),
        lines: row.lines.clone(),
        reason: row.reason,
    }
}

pub fn retry_after(status: LyricsStatus, reason: Reason, now: i64) -> i64 {
    if status.is_found() {
        return now + 30 * DAY_MS;
    }
    match reason {
        Reason::Network => now + HOUR_MS,
        _ => now + 3 * DAY_MS,
    }
}

/// A network blip must never replace lyrics we already have.
pub fn may_overwrite(existing: &LyricsStatus, incoming: Reason) -> bool {
    !(existing.is_found() && incoming == Reason::Network)
}

pub fn missing_doc(track_id: i64, reason: Reason) -> LyricsDoc {
    LyricsDoc {
        track_id,
        status: LyricsStatus::Missing,
        provider: None,
        provider_name: None,
        lines: Vec::new(),
        reason,
    }
}

/// Emits at most one event per completed lookup; a newer request supersedes a
/// queued one, and a lookup already in flight finishes in order before it.
pub struct LyricsService {
    tx: Sender<Request>,
}

impl LyricsService {
    pub fn spawn(
        app: AppHandle,
        db: Arc<Database>,
        island: crate::windows::island::IslandHandle,
    ) -> Result<Self, AppError> {
        let (tx, rx) = mpsc::channel::<Request>();

        thread::Builder::new()
            .name("spot-lyrics".into())
            .spawn(move || {
                // Remember the most recent resolved lyrics in memory so the Dynamic Island
                // (which sends cache-only `allow_network: false` requests) immediately receives
                // live lyrics for streaming tracks too, even though streams aren't cached in SQLite.
                let mut last_doc: Option<LyricsDoc> = None;
                while let Ok(first) = rx.recv() {
                    // Burst: keep only the newest queued request, drop older ones.
                    // A cache-read (`allow_network: false`, sent by the island)
                    // must never supersede a queued network lookup: the main
                    // window's request is the only one that can fetch.
                    let mut newest = first;
                    while let Ok(newer) = rx.try_recv() {
                        if newest.allow_network && !newer.allow_network {
                            continue;
                        }
                        newest = newer;
                    }
                    let doc = if !newest.allow_network
                        && !newest.refresh
                        && let Some(cached) = last_doc.as_ref()
                        && cached.track_id == newest.track_id
                        && cached.status.is_found()
                    {
                        cached.clone()
                    } else {
                        let resolved = lookup(&db, &newest);
                        if resolved.status.is_found() || newest.allow_network {
                            last_doc = Some(resolved.clone());
                        }
                        resolved
                    };
                    island.on_lyrics(doc.clone());
                    if let Err(error) = app.emit("lyrics-updated", &doc) {
                        eprintln!("failed to emit lyrics event: {error}");
                    }
                }
            })
            .map_err(|error| {
                AppError::new(
                    crate::error::ErrorCode::DatabaseError,
                    format!("Cannot start the lyrics worker: {error}"),
                )
            })?;

        Ok(Self { tx })
    }

    /// Queue a lookup. Never blocks on network.
    pub fn request(&self, request: Request) {
        if self.tx.send(request).is_err() {
            eprintln!("lyrics worker is gone; request dropped");
        }
    }
}

fn lookup(db: &Database, request: &Request) -> LyricsDoc {
    let track = match db.track_by_id(request.track_id) {
        Ok(track) => track,
        Err(error) => {
            eprintln!("lyrics: could not read track {}: {error}", request.track_id);
            return missing_doc(request.track_id, Reason::None);
        }
    };
    // Streaming track: no library row, so nothing to cache against. The query
    // comes from the queue entry that is playing.
    // ponytail: re-fetches on every play; cache per provider track when streams persist.
    let cacheable = track.is_some();
    let query = match track {
        Some(track) => Query {
            title: track.title,
            artist: track.artist,
            album: track.album,
            duration_ms: track.duration_ms,
        },
        None => match request.meta.clone() {
            Some(meta) => meta,
            None => return missing_doc(request.track_id, Reason::None),
        },
    };

    let ids = resolve_sources(&request.sources);
    let key = sources_key(&request.sources);
    let now = now_ms();
    // No library row → no lyrics row: the FK would reject it anyway.
    let existing = if cacheable {
        db.cached_lyrics(request.track_id).ok().flatten()
    } else {
        None
    };

    if let Some(row) = &existing
        && let Some(doc) = cache_hit(row, &key, now, request.refresh)
    {
        return LyricsDoc {
            track_id: request.track_id,
            ..doc
        };
    }

    if ids.is_empty() {
        let doc = missing_doc(request.track_id, Reason::NoSources);
        if !cacheable {
            return doc;
        }
        return store_and_return(
            db,
            request.track_id,
            doc,
            key,
            now,
            existing.as_ref().map(|row| row.status),
        );
    }

    if !request.allow_network {
        // Offline: reuse whatever we already have, else say why.
        if let Some(row) = &existing
            && row.status.is_found()
        {
            return LyricsDoc {
                track_id: request.track_id,
                ..doc_from_row(row)
            };
        }
        return missing_doc(request.track_id, Reason::Off);
    }

    let deadline = Instant::now() + LOOKUP_BUDGET;
    let walk = walk_sources(&ids, &query, deadline);

    let (status, provider, lines, reason) = match walk.result {
        Some((provider, parsed)) => (
            parsed.status,
            Some(provider.to_string()),
            parsed.lines,
            Reason::None,
        ),
        None => (
            LyricsStatus::Missing,
            None,
            Vec::new(),
            // A deadline cut or a chain where nobody answered at all is a
            // network failure (short retry); anything else is a real miss.
            if walk.deadline_cut || !walk.answered {
                Reason::Network
            } else {
                Reason::None
            },
        ),
    };

    let doc = LyricsDoc {
        track_id: request.track_id,
        status,
        provider: provider.clone(),
        provider_name: provider
            .as_deref()
            .and_then(catalog::by_id)
            .map(|source| source.name.to_string()),
        lines,
        reason,
    };

    // Streaming tracks are not in `tracks`, so `store_lyrics` would violate the
    // foreign key; the document still goes out, it just is not cached.
    if !cacheable {
        return doc;
    }

    store_and_return(
        db,
        request.track_id,
        doc,
        key,
        now,
        existing.as_ref().map(|row| row.status),
    )
}

fn store_and_return(
    db: &Database,
    track_id: i64,
    doc: LyricsDoc,
    key: String,
    now: i64,
    existing: Option<LyricsStatus>,
) -> LyricsDoc {
    if let Some(existing) = existing
        && !may_overwrite(&existing, doc.reason)
        && let Some(row) = db.cached_lyrics(track_id).ok().flatten()
    {
        // Keep the good row on a network blip and show it rather than an error.
        return LyricsDoc {
            track_id,
            ..doc_from_row(&row)
        };
    }
    let row = StoredLyrics {
        status: doc.status,
        provider: doc.provider.clone(),
        sources_key: key,
        lines: doc.lines.clone(),
        reason: doc.reason,
        fetched_at: now,
        retry_after: retry_after(doc.status, doc.reason, now),
    };
    if let Err(error) = db.store_lyrics(track_id, &row) {
        eprintln!("lyrics: could not cache track {track_id}: {error}");
    }
    doc
}

/// Outcome of one chain walk.
#[derive(Debug, Default)]
pub struct Walk {
    /// First synced result, else the first held plain result.
    pub result: Option<(&'static str, Parsed)>,
    /// At least one host answered (a hit or an HTTP-level miss).
    pub answered: bool,
    /// The 12 s budget ran out before the whole chain was tried.
    pub deadline_cut: bool,
}

/// Walk the enabled sources in order: first synced wins, first plain is held.
fn walk_sources(ids: &[&'static str], query: &Query, deadline: Instant) -> Walk {
    let mut walk = Walk::default();
    let mut held_plain: Option<(&'static str, Parsed)> = None;
    for id in ids {
        if Instant::now() >= deadline {
            walk.deadline_cut = true;
            break;
        }
        match sources::fetch(id, query, deadline) {
            Ok(parsed) => {
                walk.answered = true;
                if parsed.status == LyricsStatus::Synced {
                    walk.result = Some((id, parsed));
                    return walk;
                }
                if held_plain.is_none() {
                    held_plain = Some((id, parsed));
                }
            }
            Err(sources::Miss::Answered) => walk.answered = true,
            Err(sources::Miss::Unreachable) => {}
        }
    }
    walk.result = held_plain;
    walk
}

/// The catalogue, for Settings. Never touches the network.
pub fn sources_catalog() -> Vec<SourceInfo> {
    catalog::SOURCES.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::model::LyricsLine;

    fn lines(t: &[u64]) -> Vec<LyricsLine> {
        t.iter()
            .map(|t| LyricsLine {
                t: *t,
                s: format!("line {t}"),
                words: None,
                agent: None,
            })
            .collect()
    }

    #[test]
    fn unknown_and_unavailable_ids_are_dropped_in_caller_order() {
        let ids = resolve_sources(&[
            "kugou".into(),
            "genius".into(),
            "nope".into(),
            "lrclib".into(),
            "kugou".into(),
        ]);
        assert_eq!(ids, vec!["kugou", "lrclib"]);
    }

    #[test]
    fn sources_key_is_the_resolved_order() {
        assert_eq!(
            sources_key(&["kugou".into(), "lrclib".into()]),
            "kugou|lrclib"
        );
        assert_eq!(sources_key(&[]), "");
    }

    #[test]
    fn cached_row_is_reused_only_for_the_same_list_and_retry_window() {
        let row = StoredLyrics {
            status: LyricsStatus::Synced,
            provider: Some("lrclib".into()),
            sources_key: "lrclib|kugou".into(),
            lines: lines(&[1_000]),
            reason: Reason::None,
            fetched_at: 1_000,
            retry_after: 5_000,
        };
        assert!(cache_hit(&row, "lrclib|kugou", 2_000, false).is_some());
        assert!(cache_hit(&row, "kugou|lrclib", 2_000, false).is_none());
        assert!(cache_hit(&row, "lrclib|kugou", 6_000, false).is_none());
        // `refresh` re-runs the chain (design: "refresh re-runs the chain",
        // "Try again" must escape a cached miss with a 3-day retry window).
        assert!(cache_hit(&row, "lrclib|kugou", 6_000, true).is_none());
        assert!(cache_hit(&row, "lrclib|kugou", 2_000, true).is_none());
    }

    #[test]
    fn a_deadline_cut_or_silent_chain_is_a_network_reason() {
        // Mirrors `lookup`'s reason choice from a Walk.
        assert_eq!(
            walk_reason(Walk {
                result: None,
                answered: true,
                deadline_cut: true
            }),
            Reason::Network
        );
        assert_eq!(
            walk_reason(Walk {
                result: None,
                answered: false,
                deadline_cut: false
            }),
            Reason::Network
        );
        assert_eq!(
            walk_reason(Walk {
                result: None,
                answered: true,
                deadline_cut: false
            }),
            Reason::None
        );
    }

    fn walk_reason(walk: Walk) -> Reason {
        if walk.result.is_some() {
            return Reason::None;
        }
        if walk.deadline_cut || !walk.answered {
            Reason::Network
        } else {
            Reason::None
        }
    }

    #[test]
    fn network_misses_are_short_lived_and_never_replace_found_rows() {
        assert_eq!(
            retry_after(LyricsStatus::Synced, Reason::None, 0),
            30 * DAY_MS
        );
        assert_eq!(
            retry_after(LyricsStatus::Missing, Reason::None, 0),
            3 * DAY_MS
        );
        assert_eq!(
            retry_after(LyricsStatus::Missing, Reason::Network, 0),
            HOUR_MS
        );
        assert!(!may_overwrite(&LyricsStatus::Synced, Reason::Network));
        assert!(may_overwrite(&LyricsStatus::Missing, Reason::Network));
    }

    #[test]
    fn empty_source_list_is_a_no_sources_miss_without_network() {
        let doc = missing_doc(7, Reason::NoSources);
        assert_eq!(doc.status, LyricsStatus::Missing);
        assert_eq!(doc.reason, Reason::NoSources);
        assert!(doc.lines.is_empty());
    }

    #[test]
    fn catalogue_is_exposed_for_settings() {
        assert_eq!(sources_catalog().len(), 11);
    }

    #[test]
    fn cache_reads_never_supersede_a_queued_network_lookup() {
        // Mirrors the worker's coalescing rule: `newest` is what runs.
        let keep = |first: Request, burst: Vec<Request>| {
            let mut newest = first;
            for newer in burst {
                if newest.allow_network && !newer.allow_network {
                    continue;
                }
                newest = newer;
            }
            newest
        };
        let req = |allow_network: bool, track_id: i64| Request {
            track_id,
            sources: vec!["lrclib".into()],
            allow_network,
            refresh: false,
            meta: None,
        };
        assert_eq!(keep(req(true, 1), vec![req(false, 2)]).track_id, 1);
        assert_eq!(keep(req(false, 1), vec![req(true, 2)]).track_id, 2);
        assert_eq!(keep(req(true, 1), vec![req(true, 2)]).track_id, 2);
        assert_eq!(keep(req(false, 1), vec![req(false, 2)]).track_id, 2);
    }
}
