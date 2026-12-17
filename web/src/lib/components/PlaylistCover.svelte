<script lang="ts">
	// A playlist's sleeve: four album covers in a 2×2 grid once it holds four albums, the
	// first album's cover before that, and the label's printed sleeve (its name) when empty.
	import Cover from './Cover.svelte';

	let {
		ids,
		title = '',
		size = 256
	}: {
		ids: readonly string[];
		title?: string;
		size?: 64 | 128 | 256 | 512 | 1024;
	} = $props();

	const HALF = { 64: 64, 128: 64, 256: 128, 512: 256, 1024: 512 } as const;
</script>

{#if ids.length >= 4}
	<div class="mosaic">
		{#each ids.slice(0, 4) as id (id)}
			<Cover {id} size={HALF[size]} />
		{/each}
	</div>
{:else}
	<Cover id={ids[0]} {title} {size} />
{/if}

<style>
	.mosaic {
		display: grid;
		grid-template-columns: 1fr 1fr;
		aspect-ratio: 1;
		width: 100%;
		background: var(--bg-lift);
	}
</style>
