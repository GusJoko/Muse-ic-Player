<script lang="ts">
	import type { MoodChip } from '$lib/services/tauri/innertube';

	interface Props {
		chips?: MoodChip[];
		activeParams?: string | null;
		onSelect?: (params: string) => void;
	}

	let { chips = [], activeParams = null, onSelect = () => {} }: Props = $props();

	function handleChipClick(chip: MoodChip) {
		onSelect(chip.params);
	}
</script>

<div class="mood-chips">
	{#each chips as chip}
		<button
			class={activeParams === chip.params ? 'chip active' : 'chip'}
			style:background-color={chip.color || 'var(--glass-bg)'}
			onclick={() => handleChipClick(chip)}
		>
			{chip.title}
		</button>
	{/each}
</div>

<style>
	.mood-chips {
		display: flex;
		gap: 0.75rem;
		padding: 1rem;
		overflow-x: auto;
		scrollbar-width: none;
		-ms-overflow-style: none;
	}

	.mood-chips::-webkit-scrollbar {
		display: none;
	}

	.chip {
		flex-shrink: 0;
		padding: 0.5rem 1rem;
		border: 1px solid rgba(220, 240, 255, 0.18);
		border-radius: 20px;
		font-size: 0.875rem;
		font-weight: 500;
		color: var(--text-primary);
		background: rgba(190, 222, 255, 0.11);
		cursor: pointer;
		transition: transform 0.2s ease, background-color 0.2s ease, box-shadow 0.2s ease;
		white-space: nowrap;
	}

	.chip:hover {
		transform: translateY(-2px);
		box-shadow: 0 4px 12px rgba(0, 0, 0, 0.15);
	}

	.chip.active {
		background: var(--accent-gradient);
		color: white;
		box-shadow: 0 4px 16px var(--accent-shadow);
	}

	@media (prefers-reduced-motion: reduce) {
		.chip {
			transition: none;
		}
		.chip:hover {
			transform: none;
		}
	}
</style>
