// Keep in sync with src-tauri/src/database and src-tauri/src/library (serde camelCase).

export interface MusicFolder {
  id: number;
  path: string;
  addedAt: number;
  /** Last scan that finished (any status); null before the first scan. */
  lastScannedAt: number | null;
  /** `never` | `completed` | `cancelled` | `failed` | `partial`. */
  scanStatus: string;
}

/** Tags + technical properties from M3; `title` always falls back to the file name. */
export interface Track {
  id: number;
  folderId: number;
  path: string;
  fileName: string;
  extension: string;
  fileSize: number;
  modifiedAt: number | null;
  title: string;
  artist: string | null;
  album: string | null;
  albumArtist: string | null;
  genre: string | null;
  trackNumber: number | null;
  discNumber: number | null;
  year: number | null;
  durationMs: number | null;
  bitrateKbps: number | null;
  sampleRate: number | null;
  channels: number | null;
  artworkId: number | null;
  /** Normalized artist/album ids (M5); the text columns stay the display value. */
  artistId: number | null;
  albumId: number | null;
  /** `'local'` or provider id (e.g. `'youtube-music'`) for saved streaming tracks. */
  source: string;
  /** `false` when the file disappeared from a completed scan or provider is disabled. */
  available: boolean;
  /** Optional validated HTTPS cover URL for saved streaming tracks. */
  thumbnailUrl?: string | null;
}

export interface AlbumSummary {
  id: number;
  title: string;
  artistId: number | null;
  /** Album artist display name; null for albums without one. */
  artist: string | null;
  artworkId: number | null;
  year: number | null;
  trackCount: number;
}

export interface AlbumDetail {
  album: AlbumSummary;
  tracks: Track[];
}

export interface ArtistSummary {
  id: number;
  name: string;
  artworkId: number | null;
  trackCount: number;
  albumCount: number;
}

export interface ArtistDetail {
  artist: ArtistSummary;
  albums: AlbumSummary[];
  tracks: Track[];
}

export interface Playlist {
  id: number;
  name: string;
  description: string | null;
  trackCount: number;
  createdAt: number;
  updatedAt: number;
}

export interface PlaylistDetail {
  playlist: Playlist;
  tracks: Track[];
}

export interface SearchResults {
  tracks: Track[];
  albums: AlbumSummary[];
  artists: ArtistSummary[];
  playlists: Playlist[];
}

/** Library list ordering (`get_library_tracks` `sort` argument). */
export type TrackSort = "title" | "recent";

export interface TrackArtwork {
  mime: string;
  dataBase64: string;
}

export interface LibraryTracksPage {
  tracks: Track[];
  total: number;
}

export type ScanPhase = "discovering" | "indexing";

/** Payload of the throttled `library-scan-progress` event. */
export interface ScanProgress {
  jobId: string;
  phase: ScanPhase;
  processed: number;
  total: number;
  currentFile: string | null;
}

export type ScanStatus = "completed" | "cancelled" | "failed";

export interface ScanFileError {
  path: string;
  message: string;
}

/** Payload of the `library-scan-completed` event. */
export interface ScanCompleted {
  jobId: string;
  status: ScanStatus;
  discovered: number;
  added: number;
  updated: number;
  failed: number;
  errors: ScanFileError[];
}
