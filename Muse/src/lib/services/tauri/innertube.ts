/**
 * InnerTube (YouTube Music) typed IPC wrappers
 * 
 * Off by default. User must provide auth cookies in Settings.
 */

import { invoke } from '@tauri-apps/api/core';

export interface MoodChip {
	title: string;
	params: string;
	color?: string;
}

export interface ShelfItem {
	id: string;
	title: string;
	subtitle?: string;
	thumbnailUrl?: string;
	itemType: 'track' | 'album' | 'artist' | 'playlist';
	durationMs?: number;
	artistId?: string | null;
	albumId?: string | null;
}

export interface Shelf {
	title: string;
	items: ShelfItem[];
	continuationToken?: string;
}

export interface HomeResponse {
	moodChips: MoodChip[];
	shelves: Shelf[];
}

export interface SearchResult {
	items: ShelfItem[];
	continuationToken?: string;
}

/**
 * `innertube_search` returns typed groups, matching Rust `providers::innertube::SearchResponse`.
 * Each entry is a display item; `artworkUrl` is optional for every kind.
 */
export interface InnerTubeItem {
	id: string;
	title: string;
	artist: string | null;
	album?: string | null;
	artistId?: string | null;
	albumId?: string | null;
	year?: number | null;
	name?: string;
	description?: string | null;
	trackCount?: number | null;
	durationMs?: number | null;
	artworkUrl?: string | null;
}

export interface InnerTubeSearch {
	tracks: InnerTubeItem[];
	albums: InnerTubeItem[];
	artists: InnerTubeItem[];
	playlists: InnerTubeItem[];
}

export interface SearchSuggestionEntity {
	itemType: 'track' | 'album' | 'artist' | 'playlist';
	id: string;
	title: string;
	subtitle?: string | null;
	artworkUrl?: string | null;
	artistId?: string | null;
	albumId?: string | null;
}

export interface SearchSuggestionsResponse {
	queries: string[];
	items: SearchSuggestionEntity[];
}

export interface BrowseCollection {
	id: string;
	kind: 'playlist' | 'album';
	title: string;
	subtitle?: string | null;
	description?: string | null;
	artworkUrl?: string | null;
	tracks: InnerTubeItem[];
}

export interface BrowseArtist {
	id: string;
	name: string;
	description?: string | null;
	bannerUrl?: string | null;
	latestRelease?: InnerTubeItem | null;
	topSongs: InnerTubeItem[];
	albums: InnerTubeItem[];
}

export async function setCookies(cookies: string): Promise<void> {
	return invoke('innertube_set_cookies', { cookies });
}

export async function getHome(): Promise<HomeResponse> {
	return invoke('innertube_get_home');
}

export async function browseMood(params: string): Promise<HomeResponse> {
	return invoke('innertube_browse_mood', { params });
}

export async function loadContinuation(token: string): Promise<ShelfItem[]> {
	return invoke('innertube_load_continuation', { token });
}

export async function search(query: string): Promise<InnerTubeSearch> {
	return invoke('innertube_search', { query });
}

export async function searchSuggestions(query: string): Promise<SearchSuggestionsResponse> {
	return invoke('innertube_search_suggestions', { query });
}

export async function getStreamUrl(videoId: string): Promise<string> {
	return invoke('innertube_get_stream_url', { videoId });
}

export async function browseCollection(browseId: string): Promise<BrowseCollection> {
	return invoke('innertube_browse_collection', { browseId });
}

export async function browseArtist(browseId: string): Promise<BrowseArtist> {
	return invoke('innertube_browse_artist', { browseId });
}
