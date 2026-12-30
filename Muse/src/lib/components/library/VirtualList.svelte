<script lang="ts">
	/**
	 * Virtual scrolling list - only renders visible items
	 * Reduces DOM nodes from 1000s to <50 for massive RAM savings
	 */
	
	interface Props {
		items: any[];
		itemHeight?: number;
		windowHeight?: number;
		overscan?: number;
		renderItem: any;
	}

	let props: Props = $props();
	
	let items = $derived(props.items);
	let itemHeight = $derived(props.itemHeight ?? 48);
	let windowHeight = $derived(props.windowHeight ?? 600);
	let overscan = $derived(props.overscan ?? 5);
	let renderItem = $derived(props.renderItem);

	let scrollTop = $state(0);
	let containerElement: HTMLDivElement | undefined = $state();

	// Calculate visible range with overscan
	let visibleStart = $derived(Math.max(0, Math.floor(scrollTop / itemHeight) - overscan));
	let visibleEnd = $derived(
		Math.min(items.length, Math.ceil((scrollTop + windowHeight) / itemHeight) + overscan)
	);
	let visibleItems = $derived(items.slice(visibleStart, visibleEnd));

	let offsetY = $derived(visibleStart * itemHeight);
	let totalHeight = $derived(items.length * itemHeight);

	function handleScroll(event: Event) {
		const target = event.target as HTMLDivElement;
		scrollTop = target.scrollTop;
	}
</script>

<div
	bind:this={containerElement}
	class="virtual-scroll"
	style:height="{windowHeight}px"
	onscroll={handleScroll}
>
	<div class="virtual-spacer" style:height="{totalHeight}px">
		<div class="virtual-content" style:transform="translateY({offsetY}px)">
			{#each visibleItems as item, index (visibleStart + index)}
				<div class="virtual-item" style:height="{itemHeight}px">
					{@render renderItem(item, visibleStart + index)}
				</div>
			{/each}
		</div>
	</div>
</div>

<style>
	.virtual-scroll {
		overflow-y: auto;
		overflow-x: hidden;
		position: relative;
		scrollbar-width: thin;
		scrollbar-color: rgba(255, 255, 255, 0.2) transparent;
	}

	.virtual-spacer {
		position: relative;
		width: 100%;
	}

	.virtual-content {
		position: absolute;
		top: 0;
		left: 0;
		right: 0;
		will-change: transform;
	}

	.virtual-item {
		display: flex;
		align-items: center;
	}
</style>
