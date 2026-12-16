<script lang="ts">
	// Calls `more` when scrolled into view (infinite lists over cursor pagination).
	let { more, done, loading }: { more: () => void; done: boolean; loading: boolean } = $props();
	let el: HTMLDivElement | undefined = $state();

	$effect(() => {
		if (!el || done) return;
		const io = new IntersectionObserver(
			(entries) => {
				if (entries.some((e) => e.isIntersecting) && !loading) more();
			},
			{ rootMargin: '600px' }
		);
		io.observe(el);
		return () => io.disconnect();
	});
</script>

<div bind:this={el} class="more">
	{#if loading}<span class="muted small">Loading…</span>{/if}
</div>

<style>
	.more {
		min-height: 2rem;
		display: grid;
		place-items: center;
		padding: 1rem;
	}
</style>
