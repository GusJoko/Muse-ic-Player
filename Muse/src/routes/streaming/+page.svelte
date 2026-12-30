<script lang="ts">
	import { onMount } from 'svelte';
	import MoodChips from '$lib/components/home/MoodChips.svelte';
	import Shelf from '$lib/components/home/Shelf.svelte';
	import {
		getHome,
		browseMood,
		type HomeResponse,
		type ShelfItem
	} from '$lib/services/tauri/innertube';
	import { providerPlay } from '$lib/services/tauri/providers';

	let homeData: HomeResponse | null = $state(null);
	let activeParams: string | null = $state(null);
	let loading = $state(true);
	let error: string | null = $state(null);
	let playingId: string | null = $state(null);
	let notice: string | null = $state(null);

	onMount(async () => {
		await loadHome();
	});

	async function loadHome() {
		loading = true;
		error = null;
		try {
			homeData = await getHome();
		} catch (err) {
			error = err instanceof Error ? err.message : 'Failed to load home feed';
			console.error('InnerTube home error:', err);
		} finally {
			loading = false;
		}
	}

	async function handleMoodSelect(params: string) {
		if (activeParams === params) {
			// Deselect - reload default home
			activeParams = null;
			await loadHome();
			return;
		}

		activeParams = params;
		loading = true;
		error = null;
		try {
			homeData = await browseMood(params);
		} catch (err) {
			error = err instanceof Error ? err.message : 'Failed to load mood';
			console.error('InnerTube browse mood error:', err);
		} finally {
			loading = false;
		}
	}

	async function handleItemClick(item: ShelfItem) {
		if (item.itemType !== 'track') {
			// ponytail: album/artist/playlist browse needs a backend browse command.
			notice = `${item.itemType} pages are not available yet.`;
			return;
		}

		playingId = item.id;
		error = null;
		notice = null;
		try {
			await providerPlay('youtube-music', {
				id: item.id,
				title: item.title,
				artist: item.subtitle ?? null,
				album: null,
				durationMs: item.durationMs ?? null,
				thumbnailUrl: item.thumbnailUrl ?? null
			});
		} catch (err) {
			error = err instanceof Error ? err.message : 'Failed to play track';
		} finally {
			playingId = null;
		}
	}
</script>

<section class="streaming-home">
	<header>
		<h1>YouTube Music</h1>
		<button class="refresh-btn" onclick={loadHome} disabled={loading}>
			{loading ? '⟳ Loading...' : '↻ Refresh'}
		</button>
	</header>

	{#if notice}
		<div class="notice" role="status">{notice}</div>
	{/if}

	{#if error}
		<div class="error" role="alert">
			<p>{error}</p>
			<button onclick={loadHome}>Try Again</button>
		</div>
	{/if}

	{#if homeData}
		{#if homeData.moodChips.length > 0}
			<MoodChips
				chips={homeData.moodChips}
				{activeParams}
				onSelect={handleMoodSelect}
			/>
		{/if}

		{#if loading}
			<div class="loading">Loading shelves...</div>
		{:else if homeData.shelves.length > 0}
			{#each homeData.shelves as shelf}
				<Shelf {shelf} onItemClick={handleItemClick} />
			{/each}
		{:else}
			<div class="empty">No content available</div>
		{/if}
	{:else if loading}
		<div class="loading">
			<div class="spinner"></div>
			Loading home feed...
		</div>
	{/if}

	{#if playingId}
		<div class="toast">▶ Starting playback...</div>
	{/if}
</section>

<style>
	.streaming-home {
		display: flex;
		flex-direction: column;
		gap: 1rem;
		padding: 1.5rem;
		max-width: 1600px;
		margin: 0 auto;
	}

	header {
		display: flex;
		justify-content: space-between;
		align-items: center;
		margin-bottom: 1rem;
	}

	h1 {
		font-size: 2rem;
		font-weight: 700;
		color: var(--text-primary);
	}

	.refresh-btn {
		padding: 0.5rem 1rem;
		border: none;
		border-radius: 20px;
		background: var(--glass-bg);
		color: var(--text-primary);
		font-size: 0.875rem;
		font-weight: 500;
		cursor: pointer;
		transition: all 0.2s ease;
	}

	.refresh-btn:hover:not(:disabled) {
		background: var(--glass-bg-darker);
		transform: rotate(180deg);
	}

	.refresh-btn:disabled {
		opacity: 0.5;
		cursor: not-allowed;
	}

	.notice {
		padding: 1rem;
		border-radius: 12px;
		background: rgba(255, 255, 255, 0.08);
		border: 1px solid rgba(255, 255, 255, 0.14);
		color: var(--text-secondary);
	}

	.error {
		padding: 1rem;
		border-radius: 12px;
		background: rgba(255, 59, 48, 0.15);
		border: 1px solid rgba(255, 59, 48, 0.3);
		color: #ff6b6b;
	}

	.error p {
		margin: 0 0 0.5rem 0;
	}

	.error button {
		padding: 0.5rem 1rem;
		border: none;
		border-radius: 8px;
		background: rgba(255, 255, 255, 0.1);
		color: white;
		font-size: 0.875rem;
		cursor: pointer;
		transition: background 0.2s ease;
	}

	.error button:hover {
		background: rgba(255, 255, 255, 0.2);
	}

	.loading,
	.empty {
		padding: 2rem;
		text-align: center;
		color: var(--text-secondary);
		font-size: 0.875rem;
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 1rem;
	}

	.spinner {
		width: 32px;
		height: 32px;
		border: 3px solid rgba(255, 255, 255, 0.1);
		border-top-color: var(--accent);
		border-radius: 50%;
		animation: spin 0.8s linear infinite;
	}

	@keyframes spin {
		to { transform: rotate(360deg); }
	}

	.toast {
		position: fixed;
		bottom: 2rem;
		left: 50%;
		transform: translateX(-50%);
		padding: 0.75rem 1.5rem;
		border-radius: 20px;
		background: rgba(0, 0, 0, 0.9);
		backdrop-filter: blur(20px);
		color: white;
		font-size: 0.875rem;
		font-weight: 500;
		box-shadow: 0 8px 24px rgba(0, 0, 0, 0.4);
		animation: slideUp 0.3s ease;
	}

	@keyframes slideUp {
		from {
			opacity: 0;
			transform: translateX(-50%) translateY(20px);
		}
		to {
			opacity: 1;
			transform: translateX(-50%) translateY(0);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.refresh-btn:hover:not(:disabled) {
			transform: none;
		}
	}
</style>
