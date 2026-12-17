<script lang="ts">
	// Tells the user when a newer app version is available: after the server updated
	// itself (pushed release → self-update → restart) or when new web assets are live.
	import { updated } from '$app/state';
	import { live } from '#lib/stores/live.svelte.js';
	import { fade } from 'svelte/transition';
	import { ms } from '#lib/motion.js';

	let dismissed = $state(false);
	const show = $derived(!dismissed && (updated.current || live.serverRestarted));

	$effect(() => {
		// The server came back with a new version: make SvelteKit look for new assets.
		if (live.serverRestarted) void updated.check();
	});

	function reload() {
		location.reload();
	}
</script>

{#if show}
	<div class="banner" role="status" transition:fade={{ duration: ms(200) }}>
		<span>
			{#if live.serverRestarted && live.serverVersion}
				Auxiox was updated to {live.serverVersion}.
			{:else}
				A new version of Auxiox is available.
			{/if}
		</span>
		<button class="btn primary" onclick={reload}>Reload</button>
		<button class="btn ghost" onclick={() => (dismissed = true)}>Later</button>
	</div>
{/if}

<style>
	.banner {
		position: fixed;
		left: 50%;
		bottom: calc(var(--tabbar) + 1rem + var(--safe-bottom));
		transform: translateX(-50%);
		z-index: 50;
		display: flex;
		align-items: center;
		gap: 0.75rem;
		padding: 0.6rem 0.6rem 0.6rem 1.1rem;
		border-radius: var(--r-lg);
		background: var(--glass);
		-webkit-backdrop-filter: var(--frost);
		backdrop-filter: var(--frost);
		border: 1px solid var(--edge);
		box-shadow: var(--sheen), var(--shadow);
		font-weight: 600;
		font-size: 0.9rem;
		max-width: calc(100vw - 2rem);
	}
	@media (min-width: 761px) {
		.banner {
			bottom: 1.5rem;
			left: calc(50% + var(--sidebar) / 2);
		}
	}
</style>
