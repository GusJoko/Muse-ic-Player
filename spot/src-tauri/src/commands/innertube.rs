//! InnerTube Tauri commands
//!
//! Network work runs on the blocking pool, never on the main thread (see AGENTS.md).
//! - `FallbackClient` is cloned out of the mutex in nanoseconds before I/O so Home,
//!   Search, Suggestions, and Artist/Collection browse run concurrently.
//! - Bounded in-memory TTL caches avoid duplicate network requests when navigating
//!   or re-querying (Metrolist / BitChord pattern).
//! - Never fires a secondary `/search` call during enrichment; enriches via `/browse`
//!   and `/next` (separate quotas) and falls back to `/music/get_search_suggestions`
//!   when `/search` is in post-403 cooldown.

use crate::providers::innertube::session::TtlCache;
use crate::providers::innertube::{
    Album, Artist, BrowseArtist, BrowseCollection, FallbackClient, HomeResponse, Playlist,
    SearchResponse, SearchSuggestionsResponse, ShelfItem, ShelfItemType, Track,
};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::State;

pub struct InnerTubeState {
    pub client: Arc<Mutex<Option<Arc<FallbackClient>>>>,
}

type ClientSlot = Arc<Mutex<Option<Arc<FallbackClient>>>>;

fn search_cache() -> &'static TtlCache<SearchResponse> {
    static CACHE: OnceLock<TtlCache<SearchResponse>> = OnceLock::new();
    CACHE.get_or_init(|| TtlCache::new(Duration::from_secs(5 * 60), 32))
}

fn suggestions_cache() -> &'static TtlCache<SearchSuggestionsResponse> {
    static CACHE: OnceLock<TtlCache<SearchSuggestionsResponse>> = OnceLock::new();
    CACHE.get_or_init(|| TtlCache::new(Duration::from_secs(5 * 60), 64))
}

fn artist_cache() -> &'static TtlCache<BrowseArtist> {
    static CACHE: OnceLock<TtlCache<BrowseArtist>> = OnceLock::new();
    CACHE.get_or_init(|| TtlCache::new(Duration::from_secs(10 * 60), 32))
}

fn collection_cache() -> &'static TtlCache<BrowseCollection> {
    static CACHE: OnceLock<TtlCache<BrowseCollection>> = OnceLock::new();
    CACHE.get_or_init(|| TtlCache::new(Duration::from_secs(10 * 60), 32))
}

fn home_cache() -> &'static TtlCache<HomeResponse> {
    static CACHE: OnceLock<TtlCache<HomeResponse>> = OnceLock::new();
    CACHE.get_or_init(|| TtlCache::new(Duration::from_secs(10 * 60), 4))
}

async fn with_client<T, F>(slot: ClientSlot, op: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&FallbackClient) -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        let client = {
            let mut guard = slot
                .lock()
                .map_err(|_| "InnerTube client lock poisoned".to_string())?;
            if guard.is_none() {
                *guard = Some(Arc::new(FallbackClient::new(None).map_err(|e| {
                    format!("Failed to create InnerTube client: {}", e.message)
                })?));
            }
            Arc::clone(guard.as_ref().expect("client just initialized"))
        };
        op(&client)
    })
    .await
    .map_err(|_| "InnerTube task failed".to_string())?
}

#[tauri::command]
pub async fn innertube_set_cookies(
    cookies: String,
    state: State<'_, InnerTubeState>,
) -> Result<(), String> {
    let slot = Arc::clone(&state.client);
    let cookies = if cookies.trim().is_empty() {
        None
    } else {
        Some(cookies.trim().to_string())
    };
    tauri::async_runtime::spawn_blocking(move || {
        let client = Arc::new(
            FallbackClient::new(cookies)
                .map_err(|e| format!("Failed to create InnerTube client: {}", e.message))?,
        );
        let mut guard = slot
            .lock()
            .map_err(|_| "InnerTube client lock poisoned".to_string())?;
        *guard = Some(client);
        crate::providers::innertube::session::clear_search_cooldown();
        Ok(())
    })
    .await
    .map_err(|_| "InnerTube task failed".to_string())?
}

#[tauri::command]
pub async fn innertube_get_home(state: State<'_, InnerTubeState>) -> Result<HomeResponse, String> {
    if let Some(cached) = home_cache().get("default") {
        return Ok(cached);
    }
    let slot = Arc::clone(&state.client);
    let res = with_client(slot, move |c| {
        c.primary()
            .and_then(|cli| cli.get_home())
            .map_err(|e| e.message)
    })
    .await?;
    home_cache().insert("default".to_string(), res.clone());
    Ok(res)
}

#[tauri::command]
pub async fn innertube_browse_mood(
    params: String,
    state: State<'_, InnerTubeState>,
) -> Result<HomeResponse, String> {
    let key = format!("mood:{params}");
    if let Some(cached) = home_cache().get(&key) {
        return Ok(cached);
    }
    let slot = Arc::clone(&state.client);
    let res = with_client(slot, move |c| {
        c.primary()
            .and_then(|cli| cli.browse_by_mood(&params))
            .map_err(|e| e.message)
    })
    .await?;
    home_cache().insert(key, res.clone());
    Ok(res)
}

#[tauri::command]
pub async fn innertube_load_continuation(
    token: String,
    state: State<'_, InnerTubeState>,
) -> Result<Vec<ShelfItem>, String> {
    let slot = Arc::clone(&state.client);
    with_client(slot, move |c| {
        c.primary()
            .and_then(|cli| cli.load_continuation(&token))
            .map_err(|e| e.message)
    })
    .await
}

fn extract_primary_artist_name(raw: &str) -> Option<String> {
    raw.split(['•', '·', ',', '&'])
        .map(str::trim)
        .find(|part| {
            !part.is_empty()
                && !part.eq_ignore_ascii_case("song")
                && !part.eq_ignore_ascii_case("video")
                && !part.eq_ignore_ascii_case("album")
                && !part.eq_ignore_ascii_case("single")
                && !part.eq_ignore_ascii_case("ep")
        })
        .map(str::to_string)
}

#[tauri::command]
pub async fn innertube_search_suggestions(
    query: String,
    state: State<'_, InnerTubeState>,
) -> Result<SearchSuggestionsResponse, String> {
    let trimmed = query.trim().to_string();
    if trimmed.is_empty() {
        return Ok(SearchSuggestionsResponse::default());
    }
    let key = trimmed.to_ascii_lowercase();
    if let Some(cached) = suggestions_cache().get(&key) {
        return Ok(cached);
    }
    let slot = Arc::clone(&state.client);
    let res = with_client(slot, move |c| {
        c.primary()
            .and_then(|cli| cli.get_search_suggestions(&trimmed))
            .map_err(|e| e.message)
    })
    .await?;
    suggestions_cache().insert(key, res.clone());
    Ok(res)
}

#[tauri::command]
pub async fn innertube_search(
    query: String,
    state: State<'_, InnerTubeState>,
) -> Result<SearchResponse, String> {
    let trimmed = query.trim().to_string();
    if trimmed.is_empty() {
        return Ok(SearchResponse {
            tracks: vec![],
            albums: vec![],
            artists: vec![],
            playlists: vec![],
        });
    }
    let cache_key = trimmed.to_ascii_lowercase();
    if let Some(cached) = search_cache().get(&cache_key) {
        return Ok(cached);
    }

    let slot = Arc::clone(&state.client);
    let res = with_client(slot, move |c| {
        let cli = c.primary().map_err(|e| e.message)?;
        let primary_res = cli.search(&trimmed);

        let mut res = match primary_res {
            Ok(r) => r,
            Err(err) => {
                // If `/search` is temporarily rate-limited or cooling down (HTTP 403/429),
                // fall back immediately to `/music/get_search_suggestions` + `/browse`
                // + `/next` (separate quotas) so the user still gets fast, rich results.
                if let Ok(sugg) = cli.get_search_suggestions(&trimmed)
                    && !sugg.items.is_empty()
                {
                    let mut tracks = Vec::new();
                    let mut albums = Vec::new();
                    let mut artists = Vec::new();
                    let mut playlists = Vec::new();
                    for item in sugg.items {
                        match item.item_type {
                            ShelfItemType::Track => tracks.push(Track {
                                id: item.id,
                                title: item.title,
                                artist: item
                                    .subtitle
                                    .as_deref()
                                    .and_then(extract_primary_artist_name),
                                album: None,
                                duration_ms: None,
                                artwork_url: item.artwork_url,
                                artist_id: item.artist_id,
                                album_id: item.album_id,
                            }),
                            ShelfItemType::Artist => artists.push(Artist {
                                id: item.id,
                                name: item.title,
                                artwork_url: item.artwork_url,
                            }),
                            ShelfItemType::Album => albums.push(Album {
                                id: item.id,
                                title: item.title,
                                artist: item.subtitle,
                                year: None,
                                artwork_url: item.artwork_url,
                            }),
                            ShelfItemType::Playlist => playlists.push(Playlist {
                                id: item.id,
                                title: item.title,
                                description: item.subtitle,
                                track_count: None,
                                artwork_url: item.artwork_url,
                            }),
                        }
                    }
                    // Enrich Artist Top Songs & Albums via `/browse` (separate quota).
                    let artist_id_to_browse = artists
                        .first()
                        .map(|a| a.id.clone())
                        .or_else(|| tracks.first().and_then(|t| t.artist_id.clone()));
                    if let Some(aid) = artist_id_to_browse
                        && aid.starts_with("UC")
                        && let Ok(browsed) = cli.browse_artist(&aid)
                    {
                        let mut seen_a_ids: HashSet<String> =
                            artists.iter().map(|a| a.id.clone()).collect();
                        if seen_a_ids.insert(browsed.id.clone()) {
                            artists.push(Artist {
                                id: browsed.id.clone(),
                                name: browsed.name.clone(),
                                artwork_url: browsed.banner_url.clone(),
                            });
                        }
                        let mut seen_t: HashSet<String> =
                            tracks.iter().map(|t| t.id.clone()).collect();
                        let mut seen_al: HashSet<String> =
                            albums.iter().map(|a| a.id.clone()).collect();
                        for song in browsed.top_songs.into_iter().take(10) {
                            if seen_t.insert(song.id.clone()) {
                                tracks.push(song);
                            }
                        }
                        for album in browsed.albums.into_iter().take(8) {
                            if seen_al.insert(album.id.clone()) {
                                albums.push(album);
                            }
                        }
                    }
                    // Guarantee related songs via `/next` radio if track list is still small.
                    if tracks.len() < 8
                        && let Some(top) = tracks.first().cloned()
                        && crate::providers::valid_video_id(&top.id)
                        && let Ok(radio) = crate::providers::youtube_music::radio_tracks(&top.id, 8)
                    {
                        let mut seen_t: HashSet<String> =
                            tracks.iter().map(|t| t.id.clone()).collect();
                        for rt in radio {
                            if seen_t.insert(rt.id.clone()) {
                                tracks.push(Track {
                                    id: rt.id,
                                    title: rt.title,
                                    artist: rt.artist,
                                    album: rt.album,
                                    duration_ms: rt.duration_ms,
                                    artwork_url: rt.thumbnail_url,
                                    artist_id: None,
                                    album_id: None,
                                });
                            }
                        }
                    }
                    return Ok(SearchResponse {
                        tracks,
                        albums,
                        artists,
                        playlists,
                    });
                }
                return Err(err.message);
            }
        };

        // Enrich sparse results below #1 Top Result using ONLY `/browse` and `/next`
        // (NEVER fire a second `/search` call, preserving anonymous search quota).
        let needs_enrichment =
            res.tracks.len() <= 4 || res.artists.is_empty() || res.albums.is_empty();

        if needs_enrichment && let Some(top_track) = res.tracks.first().cloned() {
            let mut seen_tracks: HashSet<String> =
                res.tracks.iter().map(|t| t.id.clone()).collect();
            let mut seen_artists: HashSet<String> =
                res.artists.iter().map(|a| a.id.clone()).collect();
            let mut seen_albums: HashSet<String> =
                res.albums.iter().map(|a| a.id.clone()).collect();

            if let Some(ref artist_id) = top_track.artist_id
                && artist_id.starts_with("UC")
                && let Ok(artist) = cli.browse_artist(artist_id)
            {
                if seen_artists.insert(artist.id.clone()) {
                    res.artists.push(Artist {
                        id: artist.id.clone(),
                        name: artist.name.clone(),
                        artwork_url: artist.banner_url.clone(),
                    });
                }
                for song in artist.top_songs.into_iter().take(10) {
                    if seen_tracks.insert(song.id.clone()) {
                        res.tracks.push(song);
                    }
                }
                for album in artist.albums.into_iter().take(8) {
                    if seen_albums.insert(album.id.clone()) {
                        res.albums.push(album);
                    }
                }
            }

            if res.tracks.len() < 8
                && crate::providers::valid_video_id(&top_track.id)
                && let Ok(radio) = crate::providers::youtube_music::radio_tracks(&top_track.id, 8)
            {
                for rt in radio {
                    if seen_tracks.insert(rt.id.clone()) {
                        res.tracks.push(Track {
                            id: rt.id,
                            title: rt.title,
                            artist: rt.artist,
                            album: rt.album,
                            duration_ms: rt.duration_ms,
                            artwork_url: rt.thumbnail_url,
                            artist_id: None,
                            album_id: None,
                        });
                    }
                }
            }
        }

        Ok(res)
    })
    .await?;

    search_cache().insert(cache_key, res.clone());
    Ok(res)
}

#[tauri::command]
pub async fn innertube_get_stream_url(
    video_id: String,
    state: State<'_, InnerTubeState>,
) -> Result<String, String> {
    let slot = Arc::clone(&state.client);
    with_client(slot, move |c| {
        c.try_with_fallback(|cli| cli.get_stream_url(&video_id))
            .map_err(|e| e.message)
    })
    .await
}

#[tauri::command]
pub async fn innertube_browse_collection(
    browse_id: String,
    state: State<'_, InnerTubeState>,
) -> Result<BrowseCollection, String> {
    if let Some(cached) = collection_cache().get(&browse_id) {
        return Ok(cached);
    }
    let key = browse_id.clone();
    let slot = Arc::clone(&state.client);
    let res = with_client(slot, move |c| {
        c.primary()
            .and_then(|cli| cli.browse_collection(&browse_id))
            .map_err(|e| e.message)
    })
    .await?;
    collection_cache().insert(key, res.clone());
    Ok(res)
}

#[tauri::command]
pub async fn innertube_browse_artist(
    browse_id: String,
    state: State<'_, InnerTubeState>,
) -> Result<BrowseArtist, String> {
    if let Some(cached) = artist_cache().get(&browse_id) {
        return Ok(cached);
    }
    let key = browse_id.clone();
    let slot = Arc::clone(&state.client);
    let res = with_client(slot, move |c| {
        c.primary()
            .and_then(|cli| cli.browse_artist(&browse_id))
            .map_err(|e| e.message)
    })
    .await?;
    artist_cache().insert(key, res.clone());
    Ok(res)
}
