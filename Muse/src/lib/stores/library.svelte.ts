// Frontend mirror of the SQLite library: folders, indexed tracks, scan lifecycle,
// plus the M5 browse data (albums, artists, search) that comes from the same database.
// The backend stays authoritative; this store only reflects command/event results.

import {
  addMusicFolder,
  cancelLibraryScan,
  getLibraryTracks,
  listAlbums,
  listArtists,
  listMusicFolders,
  onScanCompleted,
  onScanProgress,
  removeMusicFolder,
  scanLibrary,
  searchLibrary,
} from "$lib/services/tauri/library";
import { pickMusicFolder } from "$lib/services/folderPicker";
import { toAppError, type AppError } from "$lib/types/errors";
import type {
  AlbumSummary,
  ArtistSummary,
  MusicFolder,
  ScanCompleted,
  ScanProgress,
  SearchResults,
  Track,
  TrackSort,
} from "$lib/types/library";

const TRACK_PAGE_SIZE = 200;

export const library = $state<{
  folders: MusicFolder[];
  tracks: Track[];
  total: number;
  albums: AlbumSummary[];
  artists: ArtistSummary[];
  searchResults: SearchResults | null;
  searchQuery: string;
  sort: TrackSort;
  loading: boolean;
  scanJobId: string | null;
  progress: ScanProgress | null;
  lastScan: ScanCompleted | null;
  error: AppError | null;
}>({
  folders: [],
  tracks: [],
  total: 0,
  albums: [],
  artists: [],
  searchResults: null,
  searchQuery: "",
  sort: "title",
  loading: false,
  scanJobId: null,
  progress: null,
  lastScan: null,
  error: null,
});

let started = false;

/** Subscribes to scan events and loads the initial library snapshot. Idempotent. */
export async function initLibrary(): Promise<void> {
  if (started) return;
  started = true;
  try {
    await Promise.all([
      onScanProgress((progress) => {
        // Only one scan runs at a time; adopt its job id even if events beat the invoke reply.
        if (library.scanJobId === null || progress.jobId === library.scanJobId) {
          library.scanJobId = progress.jobId;
          library.progress = progress;
        }
      }),
      onScanCompleted((completed) => {
        if (library.scanJobId !== null && completed.jobId !== library.scanJobId) return;
        library.scanJobId = null;
        library.progress = null;
        library.lastScan = completed;
        void refreshLibrary();
      }),
    ]);
    await refreshLibrary();
  } catch (error) {
    library.error = toAppError(error);
  }
}

export async function refreshLibrary(attempt = 0): Promise<void> {
  library.loading = true;
  try {
    const [folders, page, albums, artists] = await Promise.all([
      listMusicFolders(),
      getLibraryTracks(null, library.sort, TRACK_PAGE_SIZE, 0),
      listAlbums(),
      listArtists(),
    ]);
    library.folders = folders;
    library.tracks = page.tracks;
    library.total = page.total;
    library.albums = albums;
    library.artists = artists;
    library.error = null;
  } catch (error) {
    const appErr = toAppError(error);
    // Dev WebView can mount before Tauri finishes `setup()` and manages `db`.
    if (attempt < 8 && appErr.message.includes("state not managed")) {
      await new Promise((resolve) => setTimeout(resolve, 150));
      return refreshLibrary(attempt + 1);
    }
    library.error = appErr;
  } finally {
    library.loading = false;
  }
}

/** Changes the track sort and reloads the track list. */
export async function setTrackSort(sort: TrackSort): Promise<void> {
  if (library.sort === sort) return;
  library.sort = sort;
  library.loading = true;
  try {
    const page = await getLibraryTracks(null, sort, TRACK_PAGE_SIZE, 0);
    library.tracks = page.tracks;
    library.total = page.total;
    library.error = null;
  } catch (error) {
    library.error = toAppError(error);
  } finally {
    library.loading = false;
  }
}

/** Local-only search across tracks, albums, artists, and playlists. */
export async function runSearch(query: string): Promise<void> {
  library.searchQuery = query;
  const trimmed = query.trim();
  if (!trimmed) {
    library.searchResults = null;
    return;
  }
  library.loading = true;
  try {
    library.searchResults = await searchLibrary(trimmed);
    library.error = null;
  } catch (error) {
    library.error = toAppError(error);
  } finally {
    library.loading = false;
  }
}

/** Picks a folder, registers it, and starts a scan if registration succeeded. */
export async function addFolderFromDialog(): Promise<void> {
  library.error = null;
  let path: string | null;
  try {
    path = await pickMusicFolder();
  } catch (error) {
    library.error = toAppError(error);
    return;
  }
  if (!path) return;

  try {
    await addMusicFolder(path);
  } catch (error) {
    library.error = toAppError(error);
    return;
  }
  await refreshLibrary();
  await startScan();
}

/** Removes a folder and its tracks/playlists membership, then reloads. */
export async function removeFolder(folderId: number): Promise<void> {
  library.error = null;
  try {
    await removeMusicFolder(folderId);
  } catch (error) {
    library.error = toAppError(error);
    return;
  }
  await refreshLibrary();
}

export async function startScan(): Promise<void> {
  if (library.scanJobId !== null) return;
  library.error = null;
  try {
    library.scanJobId = await scanLibrary();
  } catch (error) {
    library.scanJobId = null;
    library.error = toAppError(error);
  }
}

export async function cancelScan(): Promise<void> {
  const jobId = library.scanJobId;
  if (!jobId) return;
  library.error = null;
  try {
    await cancelLibraryScan(jobId);
  } catch (error) {
    library.error = toAppError(error);
  }
}
