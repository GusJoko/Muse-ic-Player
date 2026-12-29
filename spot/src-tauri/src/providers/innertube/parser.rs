//! InnerTube response parser - extract mood chips, shelves, tracks

use super::models::*;
use crate::error::{AppError, ErrorCode};
use serde_json::Value;

/// Parse home feed response (works for both `FEmusic_home` and `FEmusic_explore`).
pub fn parse_home(response: Value) -> Result<HomeResponse, AppError> {
    let slr = navigate_to_section_list(&response)?;
    let contents = slr
        .get("contents")
        .ok_or_else(|| AppError::new(ErrorCode::DecodeFailed, "Failed to navigate to contents"))?;

    let mut mood_chips = Vec::new();
    let mut shelves = Vec::new();
    let mut continuation_token = slr
        .get("continuations")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("nextContinuationData"))
        .and_then(|d| d.get("continuation"))
        .and_then(|t| t.as_str())
        .map(|s| s.to_string());

    // Mood chips can sit in `sectionListRenderer.header.chipCloudRenderer` or inline in `contents`.
    if let Some(chips) = slr
        .pointer("/header/chipCloudRenderer/chips")
        .and_then(|c| c.as_array())
    {
        mood_chips.extend(chips.iter().filter_map(parse_mood_chip));
    }

    extract_section_shelves(
        contents,
        &mut mood_chips,
        &mut shelves,
        &mut continuation_token,
    );

    Ok(HomeResponse {
        mood_chips,
        shelves,
        continuation_token,
    })
}

/// Parses shelves returned by a `FEmusic_home` section-list continuation request.
pub fn parse_home_continuation(response: Value) -> (Vec<Shelf>, Option<String>) {
    let mut mood_chips = Vec::new();
    let mut shelves = Vec::new();
    let mut next_token = response
        .pointer("/continuationContents/sectionListContinuation/continuations/0/nextContinuationData/continuation")
        .and_then(|t| t.as_str())
        .map(|s| s.to_string());
    if let Some(contents) =
        response.pointer("/continuationContents/sectionListContinuation/contents")
    {
        extract_section_shelves(contents, &mut mood_chips, &mut shelves, &mut next_token);
    }
    (shelves, next_token)
}

fn extract_section_shelves(
    contents: &Value,
    mood_chips: &mut Vec<MoodChip>,
    shelves: &mut Vec<Shelf>,
    continuation_token: &mut Option<String>,
) {
    for item in contents.as_array().unwrap_or(&vec![]) {
        if let Some(chips) = item
            .get("chipCloudRenderer")
            .and_then(|c| c.get("chips"))
            .and_then(|c| c.as_array())
        {
            mood_chips.extend(chips.iter().filter_map(parse_mood_chip));
        }

        if let Some(parsed) = item.get("musicCarouselShelfRenderer").and_then(parse_shelf) {
            shelves.push(parsed);
        }

        if continuation_token.is_none()
            && let Some(token) = item
                .get("continuationItemRenderer")
                .and_then(|c| c.get("continuationEndpoint"))
                .and_then(|e| e.get("continuationCommand"))
                .and_then(|cmd| cmd.get("token"))
                .and_then(|t| t.as_str())
        {
            *continuation_token = Some(token.to_string());
        }
    }
}

/// Parse search results with shelf-aware ranking:
/// 1. `musicCardShelfRenderer` ("Top result": official Artist, Song, or Album)
/// 2. Official `"Songs"` shelves ahead of `"Videos"` (so covers/lyric videos never hijack top songs)
/// 3. Both `musicResponsiveListItemRenderer` (standard desktop YTM search rows for Artists/Albums/Playlists)
///    and `musicTwoRowItemRenderer` (fallback carousels).
pub fn parse_search(response: Value) -> Result<SearchResponse, AppError> {
    navigate_to_search_contents(&response)?;

    let mut official_tracks: Vec<Track> = Vec::new();
    let mut video_tracks: Vec<Track> = Vec::new();
    let mut albums: Vec<Album> = Vec::new();
    let mut artists: Vec<Artist> = Vec::new();
    let mut playlists: Vec<Playlist> = Vec::new();

    let mut seen_tracks = std::collections::HashSet::new();
    let mut seen_albums = std::collections::HashSet::new();
    let mut seen_artists = std::collections::HashSet::new();
    let mut seen_playlists = std::collections::HashSet::new();

    let mut push_track = |track: Track, is_video: bool| {
        if seen_tracks.insert(track.id.clone()) {
            if is_video {
                video_tracks.push(track);
            } else {
                official_tracks.push(track);
            }
        } else if !is_video && let Some(pos) = video_tracks.iter().position(|t| t.id == track.id) {
            video_tracks.remove(pos);
            official_tracks.push(track);
        }
    };

    walk(&response, &mut |node| {
        // 1) Top result hero card (official Artist, Song, Album, or Playlist)
        if let Some(card) = node.get("musicCardShelfRenderer") {
            let title = card.get("title").and_then(extract_text_runs);
            let subtitle = card.get("subtitle").and_then(extract_text_runs);
            let artwork_url = card.get("thumbnail").and_then(extract_thumbnail);
            let mut top_artist: Option<(String, String)> = None;

            if let Some(nav) = card_navigation_endpoint(card) {
                if let Some(video_id) = nav
                    .get("watchEndpoint")
                    .and_then(|w| w.get("videoId"))
                    .and_then(|v| v.as_str())
                    && let Some(title) = title.clone()
                {
                    let (artist, album, duration_ms, artist_id, album_id) =
                        parse_card_subtitle(card.get("subtitle"));
                    let is_video = is_video_subtitle(card.get("subtitle"));
                    push_track(
                        Track {
                            id: video_id.to_string(),
                            title,
                            artist,
                            album,
                            duration_ms,
                            artwork_url: artwork_url.clone(),
                            artist_id,
                            album_id,
                        },
                        is_video,
                    );
                } else if let Some(browse_id) = nav
                    .get("browseEndpoint")
                    .and_then(|b| b.get("browseId"))
                    .and_then(|id| id.as_str())
                    && let Some(title) = title
                {
                    if browse_id.starts_with("UC") {
                        top_artist = Some((browse_id.to_string(), title.clone()));
                        if seen_artists.insert(browse_id.to_string()) {
                            artists.push(Artist {
                                id: browse_id.to_string(),
                                name: title,
                                artwork_url: artwork_url.clone(),
                            });
                        }
                    } else if browse_id.starts_with("MPRE") || browse_id.starts_with("OLAK") {
                        if seen_albums.insert(browse_id.to_string()) {
                            albums.push(Album {
                                id: browse_id.to_string(),
                                title,
                                artist: subtitle.clone(),
                                year: None,
                                artwork_url: artwork_url.clone(),
                            });
                        }
                    } else if (browse_id.starts_with("VL")
                        || browse_id.starts_with("PL")
                        || browse_id.starts_with("RD"))
                        && seen_playlists.insert(browse_id.to_string())
                    {
                        playlists.push(Playlist {
                            id: browse_id.to_string(),
                            title,
                            description: subtitle.clone(),
                            track_count: None,
                            artwork_url: artwork_url.clone(),
                        });
                    }
                }
            }

            // Songs or entities embedded under the Top Result card (e.g. popular tracks for the top artist)
            if let Some(contents) = card.get("contents").and_then(|c| c.as_array()) {
                for child in contents {
                    if let Some(renderer) = child.get("musicResponsiveListItemRenderer") {
                        if let Some(browse_id) = renderer_browse_id(renderer) {
                            if browse_id.starts_with("UC") {
                                if let Some(artist) = parse_responsive_artist(renderer, browse_id)
                                    && seen_artists.insert(artist.id.clone())
                                {
                                    artists.push(artist);
                                }
                                continue;
                            } else if browse_id.starts_with("MPRE") || browse_id.starts_with("OLAK")
                            {
                                if let Some(album) = parse_responsive_album(renderer, browse_id)
                                    && seen_albums.insert(album.id.clone())
                                {
                                    albums.push(album);
                                }
                                continue;
                            } else if browse_id.starts_with("VL")
                                || browse_id.starts_with("PL")
                                || browse_id.starts_with("RD")
                            {
                                if let Some(pl) = parse_responsive_playlist(renderer, browse_id)
                                    && seen_playlists.insert(pl.id.clone())
                                {
                                    playlists.push(pl);
                                }
                                continue;
                            }
                        }

                        if let Some(mut track) = parse_track(renderer) {
                            if track.artist_id.is_none()
                                && let Some((ref aid, ref aname)) = top_artist
                                && track
                                    .artist
                                    .as_deref()
                                    .map(|a| {
                                        let a_lo = a.to_ascii_lowercase();
                                        let n_lo = aname.to_ascii_lowercase();
                                        a_lo.contains(&n_lo) || n_lo.contains(&a_lo)
                                    })
                                    .unwrap_or(true)
                            {
                                track.artist_id = Some(aid.clone());
                            }
                            push_track(track, is_video_renderer(renderer));
                        }
                    }
                }
            }
        }

        // 2) Standard search shelves: "Songs", "Artists", "Albums", "Community playlists", "Videos"
        if let Some(shelf) = node.get("musicShelfRenderer") {
            let shelf_title = shelf
                .get("title")
                .and_then(extract_text_runs)
                .unwrap_or_default()
                .to_ascii_lowercase();
            let is_video_shelf = shelf_title.contains("video")
                || shelf_title.contains("episode")
                || shelf_title.contains("podcast");

            if let Some(contents) = shelf.get("contents").and_then(|c| c.as_array()) {
                for child in contents {
                    if let Some(renderer) = child.get("musicResponsiveListItemRenderer") {
                        if let Some(browse_id) = renderer_browse_id(renderer) {
                            if browse_id.starts_with("UC") {
                                if let Some(artist) = parse_responsive_artist(renderer, browse_id)
                                    && seen_artists.insert(artist.id.clone())
                                {
                                    artists.push(artist);
                                }
                                continue;
                            } else if browse_id.starts_with("MPRE") || browse_id.starts_with("OLAK")
                            {
                                if let Some(album) = parse_responsive_album(renderer, browse_id)
                                    && seen_albums.insert(album.id.clone())
                                {
                                    albums.push(album);
                                }
                                continue;
                            } else if browse_id.starts_with("VL")
                                || browse_id.starts_with("PL")
                                || browse_id.starts_with("RD")
                            {
                                if let Some(pl) = parse_responsive_playlist(renderer, browse_id)
                                    && seen_playlists.insert(pl.id.clone())
                                {
                                    playlists.push(pl);
                                }
                                continue;
                            }
                        }

                        if let Some(track) = parse_track(renderer) {
                            let is_video = is_video_shelf || is_video_renderer(renderer);
                            push_track(track, is_video);
                        }
                    }
                }
            }
        }

        // 3) Fallback carousel two-row items (albums / artists / playlists)
        if let Some(two_row) = node.get("musicTwoRowItemRenderer") {
            if is_album(two_row)
                && let Some(album) = parse_album(two_row)
                && seen_albums.insert(album.id.clone())
            {
                albums.push(album);
            } else if is_artist(two_row)
                && let Some(artist) = parse_artist(two_row)
                && seen_artists.insert(artist.id.clone())
            {
                artists.push(artist);
            } else if is_playlist(two_row)
                && let Some(playlist) = parse_playlist(two_row)
                && seen_playlists.insert(playlist.id.clone())
            {
                playlists.push(playlist);
            }
        }
    });

    // Official studio songs always come first; only append videos after them so covers never win.
    let mut tracks = official_tracks;
    tracks.extend(video_tracks);

    Ok(SearchResponse {
        tracks,
        albums,
        artists,
        playlists,
    })
}

/// Parse live search suggestions (`/music/get_search_suggestions`):
/// extracts keyword completions (`searchSuggestionRenderer`) and direct entity rows
/// (`musicResponsiveListItemRenderer`: Artist, Song, Album, Playlist).
pub fn parse_search_suggestions(response: Value) -> Result<SearchSuggestionsResponse, AppError> {
    let mut queries: Vec<String> = Vec::new();
    let mut items: Vec<SearchSuggestionEntity> = Vec::new();
    let mut seen_queries = std::collections::HashSet::new();
    let mut seen_items = std::collections::HashSet::new();

    walk(&response, &mut |node| {
        if let Some(sugg) = node.get("searchSuggestionRenderer") {
            let query = sugg
                .get("navigationEndpoint")
                .and_then(|n| n.get("searchEndpoint"))
                .and_then(|s| s.get("query"))
                .and_then(|q| q.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| sugg.get("suggestion").and_then(extract_text_runs));

            if let Some(q) = query
                && queries.len() < 6
                && seen_queries.insert(q.to_ascii_lowercase())
            {
                queries.push(q);
            }
        }

        if let Some(renderer) = node.get("musicResponsiveListItemRenderer")
            && items.len() < 6
        {
            let title = renderer
                .get("flexColumns")
                .and_then(|c| c.as_array())
                .and_then(|a| a.first())
                .and_then(|c| c.get("musicResponsiveListItemFlexColumnRenderer"))
                .and_then(|r| r.get("text"))
                .and_then(extract_text_runs);
            let subtitle = renderer
                .get("flexColumns")
                .and_then(|c| c.as_array())
                .and_then(|a| a.get(1))
                .and_then(|c| c.get("musicResponsiveListItemFlexColumnRenderer"))
                .and_then(|r| r.get("text"))
                .and_then(extract_text_runs);
            let artwork_url = renderer.get("thumbnail").and_then(extract_thumbnail);

            if let Some(bid) = renderer_browse_id(renderer)
                && is_entity_browse_id(bid)
                && let Some(title) = title
            {
                let item_type = if bid.starts_with("UC") {
                    ShelfItemType::Artist
                } else if bid.starts_with("MPRE") || bid.starts_with("OLAK") {
                    ShelfItemType::Album
                } else {
                    ShelfItemType::Playlist
                };
                if seen_items.insert(bid.to_string()) {
                    items.push(SearchSuggestionEntity {
                        item_type,
                        id: bid.to_string(),
                        title,
                        subtitle,
                        artwork_url,
                        artist_id: None,
                        album_id: None,
                    });
                }
            } else if let Some(track) = parse_track(renderer)
                && seen_items.insert(track.id.clone())
            {
                let sub = match (&track.artist, &track.album) {
                    (Some(a), Some(al)) => Some(format!("{a} • {al}")),
                    (Some(a), None) => Some(a.clone()),
                    (None, Some(al)) => Some(al.clone()),
                    (None, None) => subtitle,
                };
                items.push(SearchSuggestionEntity {
                    item_type: ShelfItemType::Track,
                    id: track.id,
                    title: track.title,
                    subtitle: sub,
                    artwork_url: track.artwork_url.or(artwork_url),
                    artist_id: track.artist_id,
                    album_id: track.album_id,
                });
            }
        }
    });

    Ok(SearchSuggestionsResponse { queries, items })
}

/// Parse continuation response
pub fn parse_continuation(response: Value) -> Result<Vec<ShelfItem>, AppError> {
    let contents = navigate_to_continuation_contents(&response)?;

    let mut items = Vec::new();
    for item in contents.as_array().unwrap_or(&vec![]) {
        if let Some(shelf_item) = parse_shelf_item(item) {
            items.push(shelf_item);
        }
    }

    Ok(items)
}

/// Parse an online playlist or album browse response (`/browse` with `browseId`).
pub fn parse_browse_collection(
    browse_id: &str,
    response: Value,
) -> Result<BrowseCollection, AppError> {
    let kind = if browse_id.starts_with("MPRE") || browse_id.starts_with("OLAK") {
        "album"
    } else {
        "playlist"
    };

    let mut title: Option<String> = None;
    let mut subtitle: Option<String> = None;
    let mut description: Option<String> = None;
    let mut artwork_url: Option<String> = None;
    let mut header_artist: Option<String> = None;
    let mut header_artist_id: Option<String> = None;
    let mut tracks: Vec<Track> = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    walk(&response, &mut |node| {
        if title.is_none()
            && let Some(header) = node
                .get("musicResponsiveHeaderRenderer")
                .or_else(|| node.get("musicDetailHeaderRenderer"))
                .or_else(|| node.get("musicImmersiveHeaderRenderer"))
        {
            title = header.get("title").and_then(extract_text_runs);
            let sub = header.get("subtitle").and_then(extract_text_runs);
            let second = header.get("secondSubtitle").and_then(extract_text_runs);
            subtitle = match (sub, second) {
                (Some(a), Some(b)) => Some(format!("{a} · {b}")),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
            description = header
                .get("description")
                .and_then(|d| {
                    d.get("musicDescriptionShelfRenderer")
                        .and_then(|s| s.get("description"))
                        .or(Some(d))
                })
                .and_then(extract_text_runs);
            artwork_url = header.get("thumbnail").and_then(extract_thumbnail);

            // Extract album/playlist artist link from straplineTextOne or subtitle runs
            for field in ["straplineTextOne", "subtitle"] {
                if let Some(runs) = header
                    .get(field)
                    .and_then(|v| v.get("runs"))
                    .and_then(|r| r.as_array())
                {
                    for run in runs {
                        if let Some(bid) = run
                            .get("navigationEndpoint")
                            .and_then(|n| n.get("browseEndpoint"))
                            .and_then(|b| b.get("browseId"))
                            .and_then(|id| id.as_str())
                            && bid.starts_with("UC")
                        {
                            if header_artist_id.is_none() {
                                header_artist_id = Some(bid.to_string());
                            }
                            if header_artist.is_none() {
                                header_artist = run
                                    .get("text")
                                    .and_then(|t| t.as_str())
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_string);
                            }
                        }
                    }
                }
            }
            if header_artist.is_none() {
                header_artist = header.get("straplineTextOne").and_then(extract_text_runs);
            }
        }

        if let Some(renderer) = node.get("musicResponsiveListItemRenderer")
            && let Some(mut track) = parse_track(renderer)
            && seen_ids.insert(track.id.clone())
        {
            // Album rows on YouTube Music often omit individual row thumbnails and album name.
            if track.artwork_url.is_none() {
                track.artwork_url = artwork_url.clone();
            }
            if kind == "album" {
                if track.album.is_none() {
                    track.album = title.clone();
                }
                if track.album_id.is_none() {
                    track.album_id = Some(browse_id.to_string());
                }
            }
            tracks.push(track);
        }
    });

    // Backfill album title / artist / artwork on tracks that were walked before the header.
    for track in &mut tracks {
        if track.artwork_url.is_none() {
            track.artwork_url = artwork_url.clone();
        }
        if kind == "album" {
            if track.album.is_none() {
                track.album = title.clone();
            }
            if track.album_id.is_none() {
                track.album_id = Some(browse_id.to_string());
            }
            if track.artist.is_none() {
                track.artist = header_artist.clone();
            }
            if track.artist_id.is_none() {
                track.artist_id = header_artist_id.clone();
            }
        }
    }

    let title = title.unwrap_or_else(|| {
        if kind == "album" {
            "Online Album".to_string()
        } else {
            "Online Playlist".to_string()
        }
    });

    Ok(BrowseCollection {
        id: browse_id.to_string(),
        kind: kind.to_string(),
        title,
        subtitle,
        description,
        artwork_url,
        tracks,
    })
}

/// Parse an online artist browse response (`/browse` with `UC...` browseId).
pub fn parse_browse_artist(browse_id: &str, response: Value) -> Result<BrowseArtist, AppError> {
    let mut name: Option<String> = None;
    let mut description: Option<String> = None;
    let mut banner_url: Option<String> = None;
    let mut top_songs: Vec<Track> = Vec::new();
    let mut albums: Vec<Album> = Vec::new();
    let mut seen_tracks = std::collections::HashSet::new();
    let mut seen_albums = std::collections::HashSet::new();

    walk(&response, &mut |node| {
        if name.is_none()
            && let Some(header) = node
                .get("musicImmersiveHeaderRenderer")
                .or_else(|| node.get("musicVisualHeaderRenderer"))
                .or_else(|| node.get("musicResponsiveHeaderRenderer"))
        {
            name = header.get("title").and_then(extract_text_runs);
            description = header
                .get("description")
                .and_then(|d| {
                    d.get("musicDescriptionShelfRenderer")
                        .and_then(|s| s.get("description"))
                        .or(Some(d))
                })
                .and_then(extract_text_runs);
            banner_url = header
                .get("thumbnail")
                .and_then(extract_banner_thumbnail)
                .or_else(|| {
                    header
                        .get("foregroundThumbnail")
                        .and_then(extract_banner_thumbnail)
                });
        }

        if description.is_none()
            && let Some(desc_shelf) = node.get("musicDescriptionShelfRenderer")
        {
            description = desc_shelf.get("description").and_then(extract_text_runs);
        }

        if let Some(renderer) = node.get("musicResponsiveListItemRenderer") {
            if let Some(bid) = renderer_browse_id(renderer)
                && (bid.starts_with("MPRE") || bid.starts_with("OLAK"))
            {
                if let Some(album) = parse_responsive_album(renderer, bid)
                    && seen_albums.insert(album.id.clone())
                {
                    albums.push(album);
                }
            } else if let Some(track) = parse_track(renderer)
                && seen_tracks.insert(track.id.clone())
            {
                top_songs.push(track);
            }
        } else if let Some(two_row) = node.get("musicTwoRowItemRenderer")
            && is_album(two_row)
            && let Some(album) = parse_album(two_row)
            && seen_albums.insert(album.id.clone())
        {
            albums.push(album);
        }
    });

    for track in &mut top_songs {
        if track.artist_id.is_none() {
            track.artist_id = Some(browse_id.to_string());
        }
        if track.artist.is_none() {
            track.artist = name.clone();
        }
    }

    let latest_release = albums.first().cloned();
    Ok(BrowseArtist {
        id: browse_id.to_string(),
        name: name.unwrap_or_else(|| "Artist".to_string()),
        description,
        banner_url,
        latest_release,
        top_songs,
        albums,
    })
}

// === Helper functions ===

fn navigate_to_section_list(response: &Value) -> Result<&Value, AppError> {
    response
        .get("contents")
        .and_then(|c| c.get("singleColumnBrowseResultsRenderer"))
        .and_then(|r| r.get("tabs"))
        .and_then(|t| t.get(0))
        .and_then(|t| t.get("tabRenderer"))
        .and_then(|r| r.get("content"))
        .and_then(|c| c.get("sectionListRenderer"))
        .ok_or_else(|| AppError::new(ErrorCode::DecodeFailed, "Failed to navigate to contents"))
}

fn navigate_to_search_contents(response: &Value) -> Result<&Value, AppError> {
    response
        .get("contents")
        .and_then(|c| c.get("tabbedSearchResultsRenderer"))
        .and_then(|r| r.get("tabs"))
        .and_then(|t| t.get(0))
        .and_then(|t| t.get("tabRenderer"))
        .and_then(|r| r.get("content"))
        .and_then(|c| c.get("sectionListRenderer"))
        .and_then(|r| r.get("contents"))
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::DecodeFailed,
                "Failed to navigate to search contents",
            )
        })
}

fn navigate_to_continuation_contents(response: &Value) -> Result<&Value, AppError> {
    response
        .get("continuationContents")
        .and_then(|c| c.get("musicShelfContinuation"))
        .and_then(|s| s.get("contents"))
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::DecodeFailed,
                "Failed to navigate to continuation contents",
            )
        })
}

fn parse_mood_chip(chip: &Value) -> Option<MoodChip> {
    let chip_data = chip.get("chipCloudChipRenderer")?;

    let title = chip_data
        .get("text")
        .and_then(|t| t.get("runs"))
        .and_then(|r| r.get(0))
        .and_then(|r| r.get("text"))
        .and_then(|t| t.as_str())?
        .to_string();

    let params = chip_data
        .get("navigationEndpoint")
        .and_then(|n| n.get("browseEndpoint"))
        .and_then(|b| b.get("params"))
        .and_then(|p| p.as_str())?
        .to_string();

    let id = format!("mood_{}", params); // Generate ID from params

    Some(MoodChip { id, title, params })
}

fn parse_shelf(shelf: &Value) -> Option<Shelf> {
    let title = shelf
        .get("header")
        .and_then(|h| h.get("musicCarouselShelfBasicHeaderRenderer"))
        .and_then(|r| r.get("title"))
        .and_then(|t| t.get("runs"))
        .and_then(|r| r.get(0))
        .and_then(|r| r.get("text"))
        .and_then(|t| t.as_str())?
        .to_string();

    let contents = shelf.get("contents")?.as_array()?;

    let items: Vec<ShelfItem> = contents.iter().filter_map(parse_shelf_item).collect();

    if items.is_empty() {
        return None;
    }

    let continuation_token = shelf
        .get("continuations")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("nextContinuationData"))
        .and_then(|d| d.get("continuation"))
        .and_then(|t| t.as_str())
        .map(|s| s.to_string());

    let id = format!("shelf_{}", title.replace(" ", "_").to_lowercase());

    Some(Shelf {
        id,
        title,
        items,
        continuation_token,
    })
}

fn parse_shelf_item(item: &Value) -> Option<ShelfItem> {
    // Try musicTwoRowItemRenderer (albums, playlists, artists)
    if let Some(two_row) = item.get("musicTwoRowItemRenderer") {
        return parse_two_row_item(two_row);
    }

    // Try musicResponsiveListItemRenderer (tracks)
    if let Some(responsive) = item.get("musicResponsiveListItemRenderer") {
        return parse_responsive_item(responsive);
    }

    None
}

fn parse_two_row_item(item: &Value) -> Option<ShelfItem> {
    let title = extract_text_runs(item.get("title")?)?;
    let subtitle = item.get("subtitle").and_then(extract_text_runs);
    let artwork_url = item.get("thumbnailRenderer").and_then(extract_thumbnail);

    let nav = item.get("navigationEndpoint")?;

    // Standard album / playlist / artist browse tile.
    if let Some(browse) = nav.get("browseEndpoint") {
        let browse_id = browse.get("browseId")?.as_str()?.trim().to_string();
        // Skip internal navigation tiles like `FEmusic_moods_and_genres` that aren't playable collections.
        if browse_id.is_empty() || browse_id.starts_with("FE") {
            return None;
        }

        let item_type = if browse_id.starts_with("MPRE") || browse_id.starts_with("OLAK") {
            ShelfItemType::Album
        } else if browse_id.starts_with("UC") {
            ShelfItemType::Artist
        } else {
            ShelfItemType::Playlist
        };

        return Some(ShelfItem {
            item_type,
            id: browse_id,
            title,
            subtitle,
            artwork_url,
            artist_id: None,
            album_id: None,
        });
    }

    // Public playlists / mixes on Home sometimes expose `watchPlaylistEndpoint.playlistId`.
    if let Some(playlist_id) = nav
        .get("watchPlaylistEndpoint")
        .and_then(|w| w.get("playlistId"))
        .and_then(|id| id.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(ShelfItem {
            item_type: ShelfItemType::Playlist,
            id: playlist_id.to_string(),
            title,
            subtitle,
            artwork_url,
            artist_id: None,
            album_id: None,
        });
    }

    None
}

fn parse_responsive_item(item: &Value) -> Option<ShelfItem> {
    let flex_columns = item.get("flexColumns")?.as_array()?;

    let title = flex_columns
        .first()
        .and_then(|c| c.get("musicResponsiveListItemFlexColumnRenderer"))
        .and_then(|r| r.get("text"))
        .and_then(extract_text_runs)?;

    let parts: Vec<String> = flex_parts(item, 1)
        .into_iter()
        .filter(|p| parse_duration_ms(p).is_none())
        .collect();
    let subtitle = if !parts.is_empty() {
        Some(parts.join(" · "))
    } else {
        flex_columns
            .get(1)
            .and_then(|c| c.get("musicResponsiveListItemFlexColumnRenderer"))
            .and_then(|r| r.get("text"))
            .and_then(extract_text_runs)
    };

    let (artist_id, album_id) = extract_flex_browse_ids(item);
    let artwork_url = item.get("thumbnail").and_then(extract_thumbnail);

    let video_id = extract_video_id(item)?;

    Some(ShelfItem {
        item_type: ShelfItemType::Track,
        id: video_id,
        title,
        subtitle,
        artwork_url,
        artist_id,
        album_id,
    })
}

fn flex_runs(renderer: &Value, index: usize) -> Option<&Vec<Value>> {
    renderer
        .get("flexColumns")?
        .as_array()?
        .get(index)?
        .get("musicResponsiveListItemFlexColumnRenderer")?
        .get("text")?
        .get("runs")?
        .as_array()
}

/// Runs of one flex column, with separators and noise words stripped.
fn flex_parts(renderer: &Value, index: usize) -> Vec<String> {
    let Some(runs) = flex_runs(renderer, index) else {
        return Vec::new();
    };
    runs.iter()
        .filter_map(|run| run.get("text").and_then(|t| t.as_str()).map(str::trim))
        .filter(|s| {
            let lower = s.to_ascii_lowercase();
            !s.is_empty()
                && *s != "•"
                && *s != "·"
                && !lower.ends_with("plays")
                && !lower.ends_with("views")
                && !lower.ends_with("listeners")
                && !lower.ends_with("subscribers")
                && !lower.eq("song")
                && !lower.eq("video")
        })
        .map(str::to_string)
        .collect()
}

/// Parses a duration string like "3:07" or "1:02:03" into milliseconds.
fn parse_duration_ms(text: &str) -> Option<u64> {
    crate::providers::youtube_music::parse_duration(text)
}

/// Extracts `videoId` from `playlistItemData`, play overlay, or flex column watchEndpoint.
fn extract_video_id(item: &Value) -> Option<String> {
    if let Some(id) = item
        .get("playlistItemData")
        .and_then(|d| d.get("videoId"))
        .and_then(|v| v.as_str())
    {
        return Some(id.to_string());
    }
    if let Some(id) = item
        .get("overlay")
        .and_then(|o| o.get("musicItemThumbnailOverlayRenderer"))
        .and_then(|r| r.get("content"))
        .and_then(|c| c.get("musicPlayButtonRenderer"))
        .and_then(|b| b.get("playNavigationEndpoint"))
        .and_then(|n| n.get("watchEndpoint"))
        .and_then(|w| w.get("videoId"))
        .and_then(|v| v.as_str())
    {
        return Some(id.to_string());
    }
    flex_runs(item, 0)?
        .iter()
        .find_map(|run| {
            run.get("navigationEndpoint")
                .and_then(|n| n.get("watchEndpoint"))
                .and_then(|w| w.get("videoId"))
                .and_then(|v| v.as_str())
        })
        .map(str::to_string)
}

/// Extracts linked `(artist_id, album_id)` from `flexColumns` run navigationEndpoints.
fn extract_flex_browse_ids(item: &Value) -> (Option<String>, Option<String>) {
    let mut artist_id = None;
    let mut album_id = None;
    let col_count = item
        .get("flexColumns")
        .and_then(|c| c.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    for col in 1..col_count {
        let Some(runs) = flex_runs(item, col) else {
            continue;
        };
        for run in runs {
            let Some(bid) = run
                .get("navigationEndpoint")
                .and_then(|n| n.get("browseEndpoint"))
                .and_then(|b| b.get("browseId"))
                .and_then(|id| id.as_str())
            else {
                continue;
            };
            if artist_id.is_none() && bid.starts_with("UC") {
                artist_id = Some(bid.to_string());
            } else if album_id.is_none() && (bid.starts_with("MPRE") || bid.starts_with("OLAK")) {
                album_id = Some(bid.to_string());
            }
        }
    }
    (artist_id, album_id)
}

fn has_target_endpoint(nav: &Value) -> bool {
    nav.get("watchEndpoint")
        .and_then(|w| w.get("videoId"))
        .and_then(|v| v.as_str())
        .is_some()
        || nav
            .get("browseEndpoint")
            .and_then(|b| b.get("browseId"))
            .and_then(|id| id.as_str())
            .is_some()
}

/// Resolves the primary navigation endpoint on a `musicCardShelfRenderer` across all
/// real YouTube Music shapes: `onTap`, `title.runs[*].navigationEndpoint`, `header`,
/// `thumbnailOverlay`, and `menu` fallback.
fn card_navigation_endpoint(card: &Value) -> Option<&Value> {
    if let Some(nav) = card.get("onTap").filter(|n| has_target_endpoint(n)) {
        return Some(nav);
    }
    if let Some(runs) = card
        .get("title")
        .and_then(|t| t.get("runs"))
        .and_then(|r| r.as_array())
    {
        for run in runs {
            if let Some(nav) = run
                .get("navigationEndpoint")
                .filter(|n| has_target_endpoint(n))
            {
                return Some(nav);
            }
        }
    }
    if let Some(header) = card.get("header") {
        if let Some(nav) = header
            .get("navigationEndpoint")
            .filter(|n| has_target_endpoint(n))
        {
            return Some(nav);
        }
        if let Some(runs) = header
            .get("musicCardShelfHeaderBasicRenderer")
            .and_then(|h| h.get("title"))
            .and_then(|t| t.get("runs"))
            .and_then(|r| r.as_array())
        {
            for run in runs {
                if let Some(nav) = run
                    .get("navigationEndpoint")
                    .filter(|n| has_target_endpoint(n))
                {
                    return Some(nav);
                }
            }
        }
    }
    if let Some(nav) = card
        .get("thumbnailOverlay")
        .and_then(|o| o.get("musicItemThumbnailOverlayRenderer"))
        .and_then(|r| r.get("content"))
        .and_then(|c| c.get("musicPlayButtonRenderer"))
        .and_then(|b| b.get("playNavigationEndpoint"))
        .filter(|n| has_target_endpoint(n))
    {
        return Some(nav);
    }
    if let Some(items) = card
        .get("menu")
        .and_then(|m| m.get("menuRenderer"))
        .and_then(|r| r.get("items"))
        .and_then(|i| i.as_array())
    {
        for item in items {
            if let Some(nav) = item
                .get("menuNavigationItemRenderer")
                .and_then(|m| m.get("navigationEndpoint"))
                .filter(|n| has_target_endpoint(n))
            {
                return Some(nav);
            }
        }
    }
    None
}

fn is_video_subtitle(subtitle_obj: Option<&Value>) -> bool {
    let Some(runs) = subtitle_obj
        .and_then(|s| s.get("runs"))
        .and_then(|r| r.as_array())
    else {
        return false;
    };
    runs.iter().any(|run| {
        run.get("text")
            .and_then(|t| t.as_str())
            .map(|s| {
                let t = s.trim();
                t.eq_ignore_ascii_case("Video")
                    || t.eq_ignore_ascii_case("Episode")
                    || t.eq_ignore_ascii_case("Podcast")
                    || t.to_ascii_lowercase().ends_with(" views")
            })
            .unwrap_or(false)
    })
}

/// Returns true when a search list row is explicitly labeled as a Video/Podcast rather than a Song.
fn is_video_renderer(item: &Value) -> bool {
    let Some(runs) = flex_runs(item, 1) else {
        return false;
    };
    runs.iter().any(|run| {
        run.get("text")
            .and_then(|t| t.as_str())
            .map(|s| {
                let t = s.trim();
                t.eq_ignore_ascii_case("Video")
                    || t.eq_ignore_ascii_case("Episode")
                    || t.eq_ignore_ascii_case("Podcast")
                    || t.to_ascii_lowercase().ends_with(" views")
            })
            .unwrap_or(false)
    })
}

fn is_entity_browse_id(bid: &str) -> bool {
    bid.starts_with("UC")
        || bid.starts_with("MPRE")
        || bid.starts_with("OLAK")
        || bid.starts_with("VL")
        || bid.starts_with("PL")
        || bid.starts_with("RD")
}

fn renderer_browse_id(item: &Value) -> Option<&str> {
    if let Some(bid) = item
        .get("navigationEndpoint")
        .and_then(|n| n.get("browseEndpoint"))
        .and_then(|b| b.get("browseId"))
        .and_then(|id| id.as_str())
    {
        return Some(bid);
    }
    flex_runs(item, 0)?.iter().find_map(|run| {
        run.get("navigationEndpoint")
            .and_then(|n| n.get("browseEndpoint"))
            .and_then(|b| b.get("browseId"))
            .and_then(|id| id.as_str())
    })
}

fn parse_responsive_artist(item: &Value, browse_id: &str) -> Option<Artist> {
    let name = item
        .get("flexColumns")?
        .as_array()?
        .first()?
        .get("musicResponsiveListItemFlexColumnRenderer")?
        .get("text")
        .and_then(extract_text_runs)?;
    let artwork_url = item.get("thumbnail").and_then(extract_thumbnail);
    Some(Artist {
        id: browse_id.to_string(),
        name,
        artwork_url,
    })
}

fn parse_responsive_album(item: &Value, browse_id: &str) -> Option<Album> {
    let title = item
        .get("flexColumns")?
        .as_array()?
        .first()?
        .get("musicResponsiveListItemFlexColumnRenderer")?
        .get("text")
        .and_then(extract_text_runs)?;
    let parts = flex_parts(item, 1);
    let artist = parts
        .iter()
        .find(|p| {
            !p.eq_ignore_ascii_case("Album")
                && !p.eq_ignore_ascii_case("Single")
                && !p.eq_ignore_ascii_case("EP")
                && p.parse::<u32>().is_err()
        })
        .cloned();
    let year = parts.iter().find_map(|p| {
        let y = p.parse::<u32>().ok()?;
        (1900..=2100).contains(&y).then_some(y)
    });
    let artwork_url = item.get("thumbnail").and_then(extract_thumbnail);
    Some(Album {
        id: browse_id.to_string(),
        title,
        artist,
        year,
        artwork_url,
    })
}

fn parse_responsive_playlist(item: &Value, browse_id: &str) -> Option<Playlist> {
    let title = item
        .get("flexColumns")?
        .as_array()?
        .first()?
        .get("musicResponsiveListItemFlexColumnRenderer")?
        .get("text")
        .and_then(extract_text_runs)?;
    let description = item
        .get("flexColumns")?
        .as_array()?
        .get(1)
        .and_then(|c| c.get("musicResponsiveListItemFlexColumnRenderer"))
        .and_then(|r| r.get("text"))
        .and_then(extract_text_runs);
    let artwork_url = item.get("thumbnail").and_then(extract_thumbnail);
    Some(Playlist {
        id: browse_id.to_string(),
        title,
        description,
        track_count: None,
        artwork_url,
    })
}

type CardSubtitleParts = (
    Option<String>,
    Option<String>,
    Option<u64>,
    Option<String>,
    Option<String>,
);

fn parse_card_subtitle(subtitle_obj: Option<&Value>) -> CardSubtitleParts {
    let mut artist = None;
    let mut album = None;
    let mut duration_ms = None;
    let mut artist_id = None;
    let mut album_id = None;

    if let Some(runs) = subtitle_obj
        .and_then(|s| s.get("runs"))
        .and_then(|r| r.as_array())
    {
        for run in runs {
            let text = run
                .get("text")
                .and_then(|t| t.as_str())
                .map(str::trim)
                .unwrap_or("");
            if text.is_empty()
                || text == "•"
                || text == "·"
                || text.eq_ignore_ascii_case("Song")
                || text.eq_ignore_ascii_case("Video")
                || text.ends_with("plays")
                || text.ends_with("views")
            {
                continue;
            }
            if let Some(bid) = run
                .get("navigationEndpoint")
                .and_then(|n| n.get("browseEndpoint"))
                .and_then(|b| b.get("browseId"))
                .and_then(|id| id.as_str())
            {
                if artist_id.is_none() && bid.starts_with("UC") {
                    artist_id = Some(bid.to_string());
                } else if album_id.is_none() && (bid.starts_with("MPRE") || bid.starts_with("OLAK"))
                {
                    album_id = Some(bid.to_string());
                }
            }
            if let Some(ms) = parse_duration_ms(text) {
                duration_ms = Some(ms);
            } else if artist.is_none() {
                artist = Some(text.to_string());
            } else if album.is_none() {
                album = Some(text.to_string());
            }
        }
    }

    (artist, album, duration_ms, artist_id, album_id)
}

fn parse_track(item: &Value) -> Option<Track> {
    // Guard against misclassifying Artist/Album/Playlist entity rows as tracks even if
    // they carry a thumbnail play overlay.
    if let Some(bid) = renderer_browse_id(item)
        && is_entity_browse_id(bid)
    {
        return None;
    }

    let flex_columns = item.get("flexColumns")?.as_array()?;

    let title = flex_columns
        .first()
        .and_then(|c| c.get("musicResponsiveListItemFlexColumnRenderer"))
        .and_then(|r| r.get("text"))
        .and_then(extract_text_runs)?;

    let parts = flex_parts(item, 1);
    let mut artist: Option<String> = None;
    let mut album: Option<String> = None;
    let mut duration_ms: Option<u64> = None;
    for part in &parts {
        if let Some(ms) = parse_duration_ms(part) {
            duration_ms = Some(ms);
        } else if artist.is_none() {
            artist = Some(part.clone());
        } else if album.is_none() {
            album = Some(part.clone());
        }
    }

    // Check remaining flex columns (e.g. album column on playlists/artist pages)
    for col in 2..flex_columns.len() {
        for part in flex_parts(item, col) {
            if duration_ms.is_none()
                && let Some(ms) = parse_duration_ms(&part)
            {
                duration_ms = Some(ms);
            } else if album.is_none() {
                album = Some(part);
            }
        }
    }

    // Fallback to fixedColumns for duration (standard on YTM playlists, albums, and artist pages)
    if duration_ms.is_none()
        && let Some(fixed) = item.get("fixedColumns").and_then(|c| c.as_array())
    {
        for col in fixed {
            if let Some(text) = col
                .get("musicResponsiveListItemFixedColumnRenderer")
                .and_then(|r| r.get("text"))
                .and_then(extract_text_runs)
                && let Some(ms) = parse_duration_ms(text.trim())
            {
                duration_ms = Some(ms);
                break;
            }
        }
    }

    let (artist_id, album_id) = extract_flex_browse_ids(item);
    let video_id = extract_video_id(item)?;
    let artwork_url = item.get("thumbnail").and_then(extract_thumbnail);

    Some(Track {
        id: video_id,
        title,
        artist,
        album,
        duration_ms,
        artwork_url,
        artist_id,
        album_id,
    })
}

fn parse_album(item: &Value) -> Option<Album> {
    let title = extract_text_runs(item.get("title")?)?;
    let subtitle_obj = item.get("subtitle")?;
    let artist = extract_text_runs(subtitle_obj);
    let year = subtitle_obj
        .get("runs")
        .and_then(|r| r.as_array())
        .and_then(|runs| {
            runs.iter().find_map(|run| {
                let text = run.get("text").and_then(|t| t.as_str())?;
                text.split(|c: char| c.is_whitespace() || c == '•' || c == '·')
                    .find_map(|token| {
                        let y = token.trim().parse::<u32>().ok()?;
                        (1900..=2100).contains(&y).then_some(y)
                    })
            })
        });
    let artwork_url = extract_thumbnail(item.get("thumbnailRenderer")?);

    let browse_id = item
        .get("navigationEndpoint")
        .and_then(|n| n.get("browseEndpoint"))
        .and_then(|b| b.get("browseId"))
        .and_then(|id| id.as_str())?
        .to_string();

    Some(Album {
        id: browse_id,
        title,
        artist,
        year,
        artwork_url,
    })
}

fn parse_artist(item: &Value) -> Option<Artist> {
    let name = extract_text_runs(item.get("title")?)?;
    let artwork_url = extract_thumbnail(item.get("thumbnailRenderer")?);

    let browse_id = item
        .get("navigationEndpoint")
        .and_then(|n| n.get("browseEndpoint"))
        .and_then(|b| b.get("browseId"))
        .and_then(|id| id.as_str())?
        .to_string();

    Some(Artist {
        id: browse_id,
        name,
        artwork_url,
    })
}

fn parse_playlist(item: &Value) -> Option<Playlist> {
    let title = extract_text_runs(item.get("title")?)?;
    let description = extract_text_runs(item.get("subtitle")?);
    let artwork_url = extract_thumbnail(item.get("thumbnailRenderer")?);

    let browse_id = item
        .get("navigationEndpoint")
        .and_then(|n| n.get("browseEndpoint"))
        .and_then(|b| b.get("browseId"))
        .and_then(|id| id.as_str())?
        .to_string();

    Some(Playlist {
        id: browse_id,
        title,
        description,
        track_count: None,
        artwork_url,
    })
}

/// Walk every object/array node depth-first, including shelves nested inside
/// `itemSectionRenderer`/`musicShelfRenderer` (YouTube Music nests search items
/// below the top level of `sectionListRenderer.contents`).
fn walk(node: &Value, visit: &mut impl FnMut(&Value)) {
    visit(node);
    match node {
        Value::Object(map) => {
            for child in map.values() {
                walk(child, visit);
            }
        }
        Value::Array(items) => {
            for item in items {
                walk(item, visit);
            }
        }
        _ => {}
    }
}

fn is_album(item: &Value) -> bool {
    item.get("navigationEndpoint")
        .and_then(|n| n.get("browseEndpoint"))
        .and_then(|b| b.get("browseId"))
        .and_then(|id| id.as_str())
        .map(|id| id.starts_with("MPRE") || id.starts_with("OLAK"))
        .unwrap_or(false)
}

fn is_artist(item: &Value) -> bool {
    item.get("navigationEndpoint")
        .and_then(|n| n.get("browseEndpoint"))
        .and_then(|b| b.get("browseId"))
        .and_then(|id| id.as_str())
        .map(|id| id.starts_with("UC"))
        .unwrap_or(false)
}

fn is_playlist(item: &Value) -> bool {
    item.get("navigationEndpoint")
        .and_then(|n| n.get("browseEndpoint"))
        .and_then(|b| b.get("browseId"))
        .and_then(|id| id.as_str())
        .map(|id| id.starts_with("VL") || id.starts_with("PL") || id.starts_with("RD"))
        .unwrap_or(false)
}

fn extract_text_runs(text_obj: &Value) -> Option<String> {
    text_obj
        .get("runs")
        .and_then(|r| r.as_array())
        .and_then(|arr| {
            let texts: Vec<String> = arr
                .iter()
                .filter_map(|run| run.get("text").and_then(|t| t.as_str()))
                .map(|s| s.to_string())
                .collect();
            if texts.is_empty() {
                None
            } else {
                Some(texts.join(" "))
            }
        })
}

fn extract_raw_thumbnail_url(thumb: &Value) -> Option<String> {
    thumb
        .get("musicThumbnailRenderer")
        .and_then(|r| r.get("thumbnail"))
        .and_then(|t| t.get("thumbnails"))
        .or_else(|| thumb.get("thumbnails"))
        .and_then(|arr| arr.as_array())
        .and_then(|arr| arr.last())
        .and_then(|last| last.get("url"))
        .and_then(|u| u.as_str())
        .map(|s| {
            if s.starts_with("//") {
                format!("https:{}", s)
            } else {
                s.to_string()
            }
        })
}

/// Preserves wide artist banner URLs as-is (avoiding square `=w544-h544` cropping).
fn extract_banner_thumbnail(thumb: &Value) -> Option<String> {
    extract_raw_thumbnail_url(thumb)
}

fn extract_thumbnail(thumb: &Value) -> Option<String> {
    extract_raw_thumbnail_url(thumb).map(|normalized| crate::providers::hd_thumbnail(&normalized))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flex(title: &str, _subtitle: &str) -> Value {
        let column = |text: &str| {
            serde_json::json!({
                "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": text }] } }
            })
        };
        let subtitle_col = serde_json::json!({
            "musicResponsiveListItemFlexColumnRenderer": {
                "text": { "runs": [
                    { "text": "The Weeknd" },
                    { "text": " • " },
                    { "text": "After Hours" },
                    { "text": " • " },
                    { "text": "3:22" }
                ] }
            }
        });
        serde_json::json!({
            "musicResponsiveListItemRenderer": {
                "playlistItemData": { "videoId": "J7p4bzqLvCw" },
                "flexColumns": [column(title), subtitle_col],
                "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
                    { "url": "https://yt3.googleusercontent.com/cover=w60-h60-l90-rj" }
                ] } } }
            }
        })
    }

    /// YouTube Music nests results inside `musicShelfRenderer` / `itemSectionRenderer`;
    /// reading only the top level of `sectionListRenderer.contents` returned nothing.
    #[test]
    fn search_walks_nested_shelves_and_parses_subtitle() {
        let response = serde_json::json!({
            "contents": { "tabbedSearchResultsRenderer": { "tabs": [{ "tabRenderer": {
                "content": { "sectionListRenderer": { "contents": [
                    { "musicShelfRenderer": { "contents": [
                        flex("Blinding Lights", "The Weeknd • After Hours • 3:22"),
                        flex("Blinding Lights", "The Weeknd • After Hours • 3:22")
                    ] } }
                ] } }
            } }] } }
        });

        let parsed = parse_search(response).expect("nested search parses");
        assert_eq!(parsed.tracks.len(), 1, "duplicate ids are deduped");
        assert_eq!(parsed.tracks[0].title, "Blinding Lights");
        assert_eq!(parsed.tracks[0].artist.as_deref(), Some("The Weeknd"));
        assert_eq!(parsed.tracks[0].album.as_deref(), Some("After Hours"));
        assert_eq!(parsed.tracks[0].duration_ms, Some(202_000));
        assert_eq!(
            parsed.tracks[0].artwork_url.as_deref(),
            Some("https://yt3.googleusercontent.com/cover=w544-h544-l90-rj")
        );
    }

    #[test]
    fn two_row_item_distinguishes_albums_playlists_and_artists() {
        let make = |browse_id: &str| {
            serde_json::json!({
                "title": { "runs": [{ "text": "Item" }] },
                "subtitle": { "runs": [{ "text": "Sub" }] },
                "thumbnailRenderer": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [] } } },
                "navigationEndpoint": { "browseEndpoint": { "browseId": browse_id } }
            })
        };
        assert_eq!(
            parse_two_row_item(&make("MPREb_abc")).unwrap().item_type,
            ShelfItemType::Album
        );
        assert_eq!(
            parse_two_row_item(&make("VLPL123")).unwrap().item_type,
            ShelfItemType::Playlist
        );
        assert_eq!(
            parse_two_row_item(&make("UCxyz")).unwrap().item_type,
            ShelfItemType::Artist
        );
    }

    #[test]
    fn browse_collection_parses_header_and_tracks() {
        let response = serde_json::json!({
            "contents": {
                "twoColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [{
                                        "musicResponsiveHeaderRenderer": {
                                            "title": { "runs": [{ "text": "Jam Galau" }] },
                                            "subtitle": { "runs": [{ "text": "Playlist · 2026" }] },
                                            "secondSubtitle": { "runs": [{ "text": "100 songs" }] },
                                            "thumbnail": {
                                                "musicThumbnailRenderer": {
                                                    "thumbnail": {
                                                        "thumbnails": [{ "url": "https://lh3.googleusercontent.com/art=w120-h120-l90-rj" }]
                                                    }
                                                }
                                            }
                                        }
                                    }]
                                }
                            }
                        }
                    }],
                    "secondaryContents": {
                        "sectionListRenderer": {
                            "contents": [{
                                "musicPlaylistShelfRenderer": {
                                    "contents": [flex("Yang Terdalam", "Noah • Taman Langit • 3:34")]
                                }
                            }]
                        }
                    }
                }
            }
        });
        let col = parse_browse_collection("VLPL_test", response).unwrap();
        assert_eq!(col.kind, "playlist");
        assert_eq!(col.title, "Jam Galau");
        assert_eq!(col.tracks.len(), 1);
        assert_eq!(col.tracks[0].title, "Yang Terdalam");
    }

    #[test]
    fn browse_artist_parses_header_top_songs_and_albums() {
        let response = serde_json::json!({
            "header": {
                "musicImmersiveHeaderRenderer": {
                    "title": { "runs": [{ "text": "Backstreet Boys" }] },
                    "description": { "runs": [{ "text": "Vocal pop group." }] },
                    "thumbnail": {
                        "musicThumbnailRenderer": {
                            "thumbnail": {
                                "thumbnails": [{ "url": "https://lh3.googleusercontent.com/banner=w544-h544-l90-rj" }]
                            }
                        }
                    }
                }
            },
            "contents": {
                "singleColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [
                                        {
                                            "musicShelfRenderer": {
                                                "title": { "runs": [{ "text": "Songs" }] },
                                                "contents": [flex("I Want It That Way", "Backstreet Boys • Millennium • 3:33")]
                                            }
                                        },
                                        {
                                            "musicCarouselShelfRenderer": {
                                                "header": {
                                                    "musicCarouselShelfBasicHeaderRenderer": {
                                                        "title": { "runs": [{ "text": "Albums" }] }
                                                    }
                                                },
                                                "contents": [{
                                                    "musicTwoRowItemRenderer": {
                                                        "title": { "runs": [{ "text": "Millennium" }] },
                                                        "subtitle": { "runs": [{ "text": "Album • 1999" }] },
                                                        "thumbnailRenderer": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [] } } },
                                                        "navigationEndpoint": { "browseEndpoint": { "browseId": "MPREb_millennium" } }
                                                    }
                                                }]
                                            }
                                        }
                                    ]
                                }
                            }
                        }
                    }]
                }
            }
        });
        let artist = parse_browse_artist("UC_bsb", response).unwrap();
        assert_eq!(artist.name, "Backstreet Boys");
        assert_eq!(artist.description.as_deref(), Some("Vocal pop group."));
        assert_eq!(artist.top_songs.len(), 1);
        assert_eq!(artist.top_songs[0].title, "I Want It That Way");
        assert_eq!(artist.albums.len(), 1);
        assert_eq!(artist.albums[0].id, "MPREb_millennium");
        assert_eq!(
            artist.latest_release.as_ref().map(|r| r.id.as_str()),
            Some("MPREb_millennium")
        );
        assert_eq!(artist.albums[0].year, Some(1999));
        assert_eq!(artist.top_songs[0].artist_id.as_deref(), Some("UC_bsb"));
    }

    #[test]
    fn search_prioritizes_official_songs_over_videos_and_parses_top_artist_card() {
        let response = serde_json::json!({
            "contents": {
                "tabbedSearchResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [
                                        {
                                            "musicCardShelfRenderer": {
                                                "onTap": {},
                                                "title": {
                                                    "runs": [{
                                                        "text": "Yorushika",
                                                        "navigationEndpoint": {
                                                            "browseEndpoint": { "browseId": "UCRIgIJQWuBJ0Cv_VlU3USNA" }
                                                        }
                                                    }]
                                                },
                                                "subtitle": {
                                                    "runs": [{ "text": "Artist" }, { "text": " • " }, { "text": "3.1M subscribers" }]
                                                },
                                                "thumbnail": {
                                                    "musicThumbnailRenderer": {
                                                        "thumbnail": {
                                                            "thumbnails": [{ "url": "https://lh3.googleusercontent.com/yorushika=w120-h120-l90-rj" }]
                                                        }
                                                    }
                                                },
                                                "contents": [{
                                                    "musicResponsiveListItemRenderer": {
                                                        "playlistItemData": { "videoId": "topCardSong1" },
                                                        "flexColumns": [
                                                            {
                                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                                    "text": { "runs": [{ "text": "Say It." }] }
                                                                }
                                                            },
                                                            {
                                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                                    "text": { "runs": [{ "text": "Song" }, { "text": " • " }, { "text": "Yorushika" }, { "text": " • " }, { "text": "4:02" }] }
                                                                }
                                                            }
                                                        ]
                                                    }
                                                }]
                                            }
                                        },
                                        {
                                            "musicShelfRenderer": {
                                                "title": { "runs": [{ "text": "Videos" }] },
                                                "contents": [{
                                                    "musicResponsiveListItemRenderer": {
                                                        "playlistItemData": { "videoId": "coverVid1" },
                                                        "flexColumns": [
                                                            {
                                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                                    "text": { "runs": [{ "text": "That's Why I Gave Up on Music (Acoustic Cover)" }] }
                                                                }
                                                            },
                                                            {
                                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                                    "text": { "runs": [{ "text": "Random Cover Channel" }, { "text": " • " }, { "text": "12K views" }, { "text": " • " }, { "text": "3:55" }] }
                                                                }
                                                            }
                                                        ]
                                                    }
                                                }]
                                            }
                                        },
                                        {
                                            "musicShelfRenderer": {
                                                "title": { "runs": [{ "text": "Songs" }] },
                                                "contents": [{
                                                    "musicResponsiveListItemRenderer": {
                                                        "playlistItemData": { "videoId": "officialSong1" },
                                                        "flexColumns": [
                                                            {
                                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                                    "text": { "runs": [{ "text": "That's Why I Gave Up on Music" }] }
                                                                }
                                                            },
                                                            {
                                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                                    "text": {
                                                                        "runs": [
                                                                            {
                                                                                "text": "Yorushika",
                                                                                "navigationEndpoint": {
                                                                                    "browseEndpoint": { "browseId": "UCRIgIJQWuBJ0Cv_VlU3USNA" }
                                                                                }
                                                                            },
                                                                            { "text": " • " },
                                                                            {
                                                                                "text": "That's Why I Gave Up on Music",
                                                                                "navigationEndpoint": {
                                                                                    "browseEndpoint": { "browseId": "MPREb_yorushika_album" }
                                                                                }
                                                                            },
                                                                            { "text": " • " },
                                                                            { "text": "4:02" }
                                                                        ]
                                                                    }
                                                                }
                                                            }
                                                        ]
                                                    }
                                                }]
                                            }
                                        }
                                    ]
                                }
                            }
                        }
                    }]
                }
            }
        });

        let parsed = parse_search(response).expect("search parses");
        assert_eq!(parsed.artists.len(), 1);
        assert_eq!(parsed.artists[0].id, "UCRIgIJQWuBJ0Cv_VlU3USNA");
        assert_eq!(parsed.artists[0].name, "Yorushika");

        assert_eq!(parsed.tracks.len(), 3);
        // Official songs (card song + Songs shelf) must strictly precede Videos shelf cover.
        assert_eq!(parsed.tracks[0].id, "topCardSong1");
        assert_eq!(
            parsed.tracks[0].artist_id.as_deref(),
            Some("UCRIgIJQWuBJ0Cv_VlU3USNA")
        );
        assert_eq!(parsed.tracks[1].id, "officialSong1");
        assert_eq!(
            parsed.tracks[1].artist_id.as_deref(),
            Some("UCRIgIJQWuBJ0Cv_VlU3USNA")
        );
        assert_eq!(
            parsed.tracks[1].album_id.as_deref(),
            Some("MPREb_yorushika_album")
        );
        assert_eq!(parsed.tracks[2].id, "coverVid1");
    }

    #[test]
    fn search_parses_responsive_artists_albums_and_playlists_with_track_ids() {
        let response = serde_json::json!({
            "contents": {
                "tabbedSearchResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [
                                        {
                                            "musicShelfRenderer": {
                                                "title": { "runs": [{ "text": "Artists" }] },
                                                "contents": [{
                                                    "musicResponsiveListItemRenderer": {
                                                        "overlay": {
                                                            "musicItemThumbnailOverlayRenderer": {
                                                                "content": {
                                                                    "musicPlayButtonRenderer": {
                                                                        "playNavigationEndpoint": {
                                                                            "watchEndpoint": { "videoId": "shouldNotBeTrack" }
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        },
                                                        "flexColumns": [
                                                            {
                                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                                    "text": {
                                                                        "runs": [{
                                                                            "text": "Backstreet Boys",
                                                                            "navigationEndpoint": {
                                                                                "browseEndpoint": { "browseId": "UC_bsb_official" }
                                                                            }
                                                                        }]
                                                                    }
                                                                }
                                                            },
                                                            {
                                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                                    "text": { "runs": [{ "text": "Artist" }] }
                                                                }
                                                            }
                                                        ]
                                                    }
                                                }]
                                            }
                                        },
                                        {
                                            "musicShelfRenderer": {
                                                "title": { "runs": [{ "text": "Albums" }] },
                                                "contents": [{
                                                    "musicResponsiveListItemRenderer": {
                                                        "navigationEndpoint": {
                                                            "browseEndpoint": { "browseId": "MPREb_millennium" }
                                                        },
                                                        "flexColumns": [
                                                            {
                                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                                    "text": { "runs": [{ "text": "Millennium" }] }
                                                                }
                                                            },
                                                            {
                                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                                    "text": { "runs": [{ "text": "Album" }, { "text": " • " }, { "text": "Backstreet Boys" }, { "text": " • " }, { "text": "1999" }] }
                                                                }
                                                            }
                                                        ]
                                                    }
                                                }]
                                            }
                                        },
                                        {
                                            "musicShelfRenderer": {
                                                "title": { "runs": [{ "text": "Community playlists" }] },
                                                "contents": [{
                                                    "musicResponsiveListItemRenderer": {
                                                        "navigationEndpoint": {
                                                            "browseEndpoint": { "browseId": "VLPL_90s_pop" }
                                                        },
                                                        "flexColumns": [
                                                            {
                                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                                    "text": { "runs": [{ "text": "90s Pop Classics" }] }
                                                                }
                                                            },
                                                            {
                                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                                    "text": { "runs": [{ "text": "Playlist • Curated" }] }
                                                                }
                                                            }
                                                        ]
                                                    }
                                                }]
                                            }
                                        },
                                        {
                                            "musicShelfRenderer": {
                                                "title": { "runs": [{ "text": "Songs" }] },
                                                "contents": [{
                                                    "musicResponsiveListItemRenderer": {
                                                        "playlistItemData": { "videoId": "bsbTrack1" },
                                                        "flexColumns": [
                                                            {
                                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                                    "text": { "runs": [{ "text": "I Want It That Way" }] }
                                                                }
                                                            },
                                                            {
                                                                "musicResponsiveListItemFlexColumnRenderer": {
                                                                    "text": {
                                                                        "runs": [
                                                                            {
                                                                                "text": "Backstreet Boys",
                                                                                "navigationEndpoint": {
                                                                                    "browseEndpoint": { "browseId": "UC_bsb_official" }
                                                                                }
                                                                            },
                                                                            { "text": " • " },
                                                                            {
                                                                                "text": "Millennium",
                                                                                "navigationEndpoint": {
                                                                                    "browseEndpoint": { "browseId": "MPREb_millennium" }
                                                                                }
                                                                            },
                                                                            { "text": " • " },
                                                                            { "text": "3:33" }
                                                                        ]
                                                                    }
                                                                }
                                                            }
                                                        ]
                                                    }
                                                }]
                                            }
                                        }
                                    ]
                                }
                            }
                        }
                    }]
                }
            }
        });

        let parsed = parse_search(response).expect("responsive search parses");
        assert_eq!(parsed.artists.len(), 1);
        assert_eq!(parsed.artists[0].id, "UC_bsb_official");
        assert_eq!(parsed.artists[0].name, "Backstreet Boys");

        assert_eq!(parsed.albums.len(), 1);
        assert_eq!(parsed.albums[0].id, "MPREb_millennium");
        assert_eq!(parsed.albums[0].artist.as_deref(), Some("Backstreet Boys"));
        assert_eq!(parsed.albums[0].year, Some(1999));

        assert_eq!(parsed.playlists.len(), 1);
        assert_eq!(parsed.playlists[0].id, "VLPL_90s_pop");
        assert_eq!(parsed.playlists[0].title, "90s Pop Classics");

        // Artist row with play overlay must NOT leak into tracks!
        assert_eq!(parsed.tracks.len(), 1);
        assert_eq!(parsed.tracks[0].id, "bsbTrack1");
        assert_eq!(
            parsed.tracks[0].artist_id.as_deref(),
            Some("UC_bsb_official")
        );
        assert_eq!(
            parsed.tracks[0].album_id.as_deref(),
            Some("MPREb_millennium")
        );
    }

    #[test]
    fn search_suggestions_parses_queries_and_entities() {
        let response = serde_json::json!({
            "contents": [
                {
                    "searchSuggestionsSectionRenderer": {
                        "contents": [
                            {
                                "searchSuggestionRenderer": {
                                    "suggestion": {
                                        "runs": [{ "text": "ado", "bold": true }]
                                    },
                                    "navigationEndpoint": {
                                        "searchEndpoint": { "query": "ado" }
                                    }
                                }
                            },
                            {
                                "searchSuggestionRenderer": {
                                    "suggestion": {
                                        "runs": [
                                            { "text": "ado", "bold": true },
                                            { "text": "re you" }
                                        ]
                                    },
                                    "navigationEndpoint": {
                                        "searchEndpoint": { "query": "adore you" }
                                    }
                                }
                            },
                            {
                                "searchSuggestionRenderer": {
                                    "suggestion": { "runs": [{ "text": "Ado" }] },
                                    "navigationEndpoint": {
                                        "searchEndpoint": { "query": "Ado" }
                                    }
                                }
                            }
                        ]
                    }
                },
                {
                    "searchSuggestionsSectionRenderer": {
                        "contents": [
                            {
                                "musicResponsiveListItemRenderer": {
                                    "navigationEndpoint": {
                                        "browseEndpoint": { "browseId": "UC_ado_official" }
                                    },
                                    "flexColumns": [
                                        {
                                            "musicResponsiveListItemFlexColumnRenderer": {
                                                "text": { "runs": [{ "text": "Ado" }] }
                                            }
                                        },
                                        {
                                            "musicResponsiveListItemFlexColumnRenderer": {
                                                "text": { "runs": [{ "text": "Artist • 36.2M monthly audience" }] }
                                            }
                                        }
                                    ]
                                }
                            },
                            {
                                "musicResponsiveListItemRenderer": {
                                    "playlistItemData": { "videoId": "vid_adore_you" },
                                    "flexColumns": [
                                        {
                                            "musicResponsiveListItemFlexColumnRenderer": {
                                                "text": { "runs": [{ "text": "Adore You" }] }
                                            }
                                        },
                                        {
                                            "musicResponsiveListItemFlexColumnRenderer": {
                                                "text": {
                                                    "runs": [
                                                        { "text": "Song" },
                                                        { "text": " • " },
                                                        {
                                                            "text": "Harry Styles",
                                                            "navigationEndpoint": {
                                                                "browseEndpoint": { "browseId": "UC_harry" }
                                                            }
                                                        },
                                                        { "text": " • " },
                                                        { "text": "Fine Line" }
                                                    ]
                                                }
                                            }
                                        }
                                    ]
                                }
                            }
                        ]
                    }
                }
            ]
        });

        let parsed = parse_search_suggestions(response).expect("suggestions parse");
        assert_eq!(parsed.queries, vec!["ado", "adore you"]);
        assert_eq!(parsed.items.len(), 2);
        assert_eq!(parsed.items[0].item_type, ShelfItemType::Artist);
        assert_eq!(parsed.items[0].id, "UC_ado_official");
        assert_eq!(parsed.items[0].title, "Ado");
        assert_eq!(parsed.items[1].item_type, ShelfItemType::Track);
        assert_eq!(parsed.items[1].id, "vid_adore_you");
        assert_eq!(parsed.items[1].artist_id.as_deref(), Some("UC_harry"));
        assert_eq!(
            parsed.items[1].subtitle.as_deref(),
            Some("Harry Styles • Fine Line")
        );
    }
}
