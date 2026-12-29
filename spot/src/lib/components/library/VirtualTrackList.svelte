<script lang="ts">
	/**
	 * Virtualized TrackList - only renders visible rows
	 * Massive RAM savings for libraries with 1000+ tracks
	 */
	import AddToPlaylistMenu from "$lib/components/library/AddToPlaylistMenu.svelte";
	import Icon from "$lib/components/ui/Icon.svelte";
	import TrackArtwork from "$lib/components/ui/TrackArtwork.svelte";
	import { formatDuration } from "$lib/format";
	import { favorites, toggleFavorite } from "$lib/stores/favorites.svelte";
	import type { Track } from "$lib/types/library";

	interface Props {
		tracks: Track[];
		currentTrackId?: number | null;
		onplay: (index: number) => void;
		onaddToQueue?: (index: number) => void;
		showAlbum?: boolean;
		onremove?: ((track: Track) => void) | null;
		windowHeight?: number;
		itemHeight?: number;
		renderItem?: any;
	}

	let props: Props = $props();

	let tracks = $derived(props.tracks);
	let currentTrackId = $derived(props.currentTrackId ?? null);
	let onplay = $derived(props.onplay);
	let onaddToQueue = $derived(props.onaddToQueue);
	let showAlbum = $derived(props.showAlbum ?? true);
	let onremove = $derived(props.onremove ?? null);
	let windowHeight = $derived(props.windowHeight ?? 600);
	let itemHeight = $derived(props.itemHeight ?? 48);

	let scrollTop = $state(0);
	let overscan = 10;

	let visibleStart = $derived(Math.max(0, Math.floor(scrollTop / itemHeight) - overscan));
	let visibleEnd = $derived(
		Math.min(tracks.length, Math.ceil((scrollTop + windowHeight) / itemHeight) + overscan)
	);
	let visibleTracks = $derived(tracks.slice(visibleStart, visibleEnd));

	let offsetY = $derived(visibleStart * itemHeight);
	let totalHeight = $derived(tracks.length * itemHeight);

	function handleScroll(event: Event) {
		const target = event.target as HTMLDivElement;
		scrollTop = target.scrollTop;
	}

	function subtitle(track: Track): string {
		const parts = [track.artist, showAlbum ? track.album : null].filter(Boolean);
		return parts.length > 0 ? parts.join(' · ') : track.extension.toUpperCase();
	}
</script>

<div
	class="virtual-track-list"
	style:height="{windowHeight}px"
	onscroll={handleScroll}
>
	<div class="virtual-spacer" style:height="{totalHeight}px">
		<ol class="track-list" style:transform="translateY({offsetY}px)">
			{#each visibleTracks as track, idx (track.id)}
				<li
					class={{
						row: true,
						current: currentTrackId === track.id,
						missing: !track.available
					}}
					style:height="{itemHeight}px"
				>
					<button
						type="button"
						class="play-col"
						aria-label={`Play ${track.title}`}
						disabled={!track.available}
						onclick={() => onplay(visibleStart + idx)}
					>
						{#if currentTrackId === track.id}
							<Icon name="pause" size={16} />
						{:else}
							<Icon name="play" size={16} />
						{/if}
					</button>

					<button
						type="button"
						class="main-col"
						aria-label={`Play ${track.title}`}
						disabled={!track.available}
						onclick={() => onplay(visibleStart + idx)}
					>
						<span class="cover">
							<TrackArtwork {track} />
						</span>
						<span class="text">
							<span class="title">{track.title}</span>
							<span class="subtitle">{subtitle(track)}</span>
						</span>
					</button>

					<span class="duration-col">{formatDuration(track.durationMs)}</span>

					<div class="actions-col">
						<button
							type="button"
							class={{ 'icon-button': true, on: favorites.ids.has(track.id) }}
							aria-label={favorites.ids.has(track.id) ? 'Unlike' : 'Like'}
							title={favorites.ids.has(track.id) ? 'Unlike' : 'Like'}
							onclick={() => void toggleFavorite(track.id)}
						>
							<Icon name={favorites.ids.has(track.id) ? 'heart-filled' : 'heart'} size={16} />
						</button>

						{#if onaddToQueue}
							<button
								type="button"
								class="icon-button"
								aria-label="Add to queue"
								title="Add to queue"
								disabled={!track.available}
								onclick={() => onaddToQueue(visibleStart + idx)}
							>
								<Icon name="plus" size={16} />
							</button>
						{/if}

						<AddToPlaylistMenu trackId={track.id} />

						{#if onremove}
							<button
								type="button"
								class="icon-button"
								aria-label="Remove"
								title="Remove"
								onclick={() => onremove?.(track)}
							>
								<Icon name="trash" size={16} />
							</button>
						{/if}
					</div>
				</li>
			{/each}
		</ol>
	</div>
</div>

<style>
	.virtual-track-list {
		overflow-y: auto;
		overflow-x: hidden;
		position: relative;
		scrollbar-width: thin;
		scrollbar-color: rgba(255, 255, 255, 0.2) transparent;
		border-radius: 12px;
	}

	.virtual-spacer {
		position: relative;
		width: 100%;
	}

	.track-list {
		position: absolute;
		top: 0;
		left: 0;
		right: 0;
		list-style: none;
		margin: 0;
		padding: 0;
		will-change: transform;
	}

	.row {
		display: grid;
		grid-template-columns: 40px minmax(0, 1fr) 60px auto;
		align-items: center;
		gap: 8px;
		padding: 4px 8px;
		border-radius: 8px;
		background: transparent;
		transition: background-color 140ms ease;
	}

	.row:hover {
		background: rgba(255, 255, 255, 0.06);
	}

	.row.current {
		background: rgba(30, 215, 96, 0.1);
	}

	.row.missing {
		opacity: 0.4;
	}

	.play-col {
		display: grid;
		place-items: center;
		width: 32px;
		height: 32px;
		padding: 0;
		border: none;
		border-radius: 50%;
		background: transparent;
		color: var(--color-text-primary);
		opacity: 0;
		transition: opacity 140ms ease;
	}

	.row:hover .play-col,
	.row.current .play-col {
		opacity: 1;
	}

	.play-col:hover {
		background: rgba(255, 255, 255, 0.1);
	}

	.main-col {
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
		padding: 0;
		border: none;
		background: transparent;
		color: inherit;
		text-align: left;
	}

	.cover {
		flex-shrink: 0;
		width: 36px;
		height: 36px;
		border-radius: 6px;
		overflow: hidden;
	}

	.text {
		display: flex;
		flex-direction: column;
		min-width: 0;
		gap: 2px;
	}

	.title,
	.subtitle {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.title {
		font-size: 14px;
		font-weight: 600;
		color: var(--color-text-primary);
	}

	.subtitle {
		font-size: 12.5px;
		color: var(--color-text-secondary);
	}

	.duration-col {
		font-size: 13px;
		color: var(--color-text-secondary);
		text-align: right;
	}

	.actions-col {
		display: flex;
		align-items: center;
		gap: 4px;
		opacity: 0;
		transition: opacity 140ms ease;
	}

	.row:hover .actions-col,
	.row:focus-within .actions-col {
		opacity: 1;
	}

	.icon-button {
		display: grid;
		place-items: center;
		width: 32px;
		height: 32px;
		padding: 0;
		border: none;
		border-radius: 50%;
		background: transparent;
		color: var(--color-text-secondary);
		transition:
			background-color 140ms ease,
			color 140ms ease;
	}

	.icon-button:hover {
		background: rgba(255, 255, 255, 0.1);
		color: var(--color-text-primary);
	}

	.icon-button.on {
		color: var(--color-accent);
	}

	.icon-button:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}
</style>
