<script lang="ts">
	// A list or a section that could not load: what failed in plain words and Try again.
	// When the connection comes back it tries again by itself.
	import { plainError, type LoadError } from '#lib/load-error.js';
	import { live } from '#lib/stores/live.svelte.js';

	let {
		what = '',
		heading = `Couldn’t load ${what}.`,
		error,
		onretry
	}: {
		/** "the albums", "what's new". */
		what?: string;
		/** In place of "Couldn't load …", for what isn't a load ("Couldn't search."). */
		heading?: string;
		error: LoadError;
		onretry: () => unknown;
	} = $props();

	let busy = $state(false);
	async function retry() {
		busy = true;
		try {
			await onretry();
		} finally {
			busy = false;
		}
	}

	// Back online: try again without being asked.
	let wasConnected = live.connected;
	$effect(() => {
		const now = live.connected;
		if (now && !wasConnected) void retry();
		wasConnected = now;
	});
</script>

<div class="failed" role="alert">
	<p>
		<strong>{heading}</strong>
		<span class="muted">{plainError(error)}</span>
	</p>
	<button class="btn" onclick={retry} disabled={busy}>{busy ? 'Trying…' : 'Try again'}</button>
</div>

<style>
	.failed {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.75rem 1rem;
		padding: 0.9rem 1rem;
		margin: 0 0 1.25rem;
		border: 1px solid var(--border);
		border-radius: var(--r-lg);
		background: var(--bg-elev);
		box-shadow: var(--sheen);
	}
	.failed p {
		margin: 0;
		flex: 1 1 18rem;
	}
	strong {
		color: var(--danger);
		font-weight: 600;
		margin-right: 0.25em;
	}
</style>
