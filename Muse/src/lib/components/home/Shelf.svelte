<script lang="ts">
	import type { Shelf, ShelfItem } from '$lib/services/tauri/innertube';
	import { loadContinuation } from '$lib/services/tauri/innertube';
	import { sizedThumbUrl } from '$lib/format';

	interface Props {
		shelf: Shelf;
		onItemClick?: (item: ShelfItem) => void;
	}

	let { shelf, onItemClick = () => {} }: Props = $props();

	let loading = $state(false);
	let items = $state<ShelfItem[]>([]);
	let continuationToken = $state<string | undefined>();
	let hasMore = $state(false);

	// Update items when shelf changes
	$effect(() => {
		items = [...shelf.items];
		continuationToken = shelf.continuationToken;
		hasMore = !!shelf.continuationToken;
	});

	async function loadMore() {
		if (!continuationToken || loading || !hasMore) return;

		loading = true;
		try {
			const moreItems = await loadContinuation(continuationToken);
			items = [...items, ...moreItems];

			// Check if response includes new continuation token
			// Parser should extract this - for now assume no more after first load
			continuationToken = undefined;
			hasMore = false;
		} catch (error) {
			console.error('Failed to load more items:', error);
			hasMore = false;
		} finally {
			loading = false;
		}
	}

	function formatDuration(ms?: number): string {
		if (!ms) return '';
		const seconds = Math.floor(ms / 1000);
		const minutes = Math.floor(seconds / 60);
		const remainingSeconds = seconds % 60;
		return `${minutes}:${remainingSeconds.toString().padStart(2, '0')}`;
	}
</script>

<section class="shelf">
	<h2>{shelf.title}</h2>
	<div class="items">
		{#each items as item}
			<button class="item" onclick={() => onItemClick(item)}>
				{#if item.thumbnailUrl}
					<img
						src={sizedThumbUrl(item.thumbnailUrl, 226) ?? item.thumbnailUrl}
						alt={item.title}
						class="thumbnail"
						loading="lazy"
						decoding="async"
					/>
				{:else}
					<div class="thumbnail placeholder">
						<span class="icon">🎵</span>
					</div>
				{/if}
				<div class="info">
					<div class="title">{item.title}</div>
					{#if item.subtitle}
						<div class="subtitle">{item.subtitle}</div>
					{/if}
					{#if item.durationMs}
						<div class="duration">{formatDuration(item.durationMs)}</div>
					{/if}
				</div>
			</button>
		{/each}
		{#if continuationToken && hasMore}
			<button class="load-more" onclick={loadMore} disabled={loading}>
				{loading ? 'Loading...' : 'Load More'}
			</button>
		{/if}
	</div>
</section>

<style>
	.shelf {
		padding: 1.5rem 1rem;
	}

	h2 {
		margin: 0 0 1rem 0;
		font-size: 1.5rem;
		font-weight: 700;
		color: var(--text-primary);
	}

	.items {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
		gap: 1rem;
	}

	.item {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		padding: 0.75rem;
		border: 1px solid rgba(220, 240, 255, 0.14);
		border-radius: 12px;
		background: rgba(190, 222, 255, 0.1);
		cursor: pointer;
		transition: transform 0.2s ease, background-color 0.2s ease, box-shadow 0.2s ease;
		text-align: left;
	}

	.item:hover {
		transform: translateY(-4px);
		background: rgba(210, 235, 255, 0.16);
		box-shadow: 0 8px 24px rgba(0, 0, 0, 0.2);
	}

	.thumbnail {
		width: 100%;
		aspect-ratio: 1;
		border-radius: 8px;
		object-fit: cover;
		background: var(--glass-bg-darker);
	}

	.thumbnail.placeholder {
		display: flex;
		align-items: center;
		justify-content: center;
		font-size: 2rem;
	}

	.info {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
	}

	.title {
		font-size: 0.875rem;
		font-weight: 600;
		color: var(--text-primary);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.subtitle {
		font-size: 0.75rem;
		color: var(--text-secondary);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.duration {
		font-size: 0.75rem;
		color: var(--text-tertiary);
	}

	.load-more {
		grid-column: 1 / -1;
		padding: 1rem;
		border: 2px dashed var(--border);
		border-radius: 12px;
		background: transparent;
		color: var(--text-secondary);
		font-size: 0.875rem;
		font-weight: 500;
		cursor: pointer;
		transition: all 0.2s ease;
	}

	.load-more:hover:not(:disabled) {
		border-color: var(--accent);
		color: var(--accent);
	}

	.load-more:disabled {
		opacity: 0.5;
		cursor: not-allowed;
	}

	@media (prefers-reduced-motion: reduce) {
		.item {
			transition: none;
		}
		.item:hover {
			transform: none;
		}
	}
</style>
