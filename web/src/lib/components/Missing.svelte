<script lang="ts">
	// A detail page whose album, artist, playlist, label, studio or work could not be shown:
	// laid out like the route's own error page, with what happened in plain words and the
	// ways on (its list, search, or trying again).
	import { page } from '$app/state';
	import type { LoadError } from '#lib/load-error.js';

	let {
		error,
		what,
		list,
		gone = 'It may have left the library, or the link may be old.',
		onretry
	}: {
		error: LoadError;
		/** "album", "studio": what the page shows. */
		what: string;
		/** Where the visitor can go instead. */
		list: { href: string; label: string };
		/** Why it may be missing, after "There's no album at this address." */
		gone?: string;
		onretry?: () => void;
	} = $props();

	const missing = $derived(error.status === 404);
	const barred = $derived(error.status === 403);
</script>

<header class="page-head">
	<div>
		<h1>{missing ? `No such ${what}` : `Couldn't open this ${what}`}</h1>
		<p class="spec">{page.url.pathname}</p>
	</div>
</header>
<p class="lead muted">
	{#if missing}
		There's no {what} at this address. {gone}
	{:else if error.status === 0}
		The server could not be reached. Check the connection, then try again.
	{:else if barred}
		This {what} isn't open to your account. If someone sent you the link, ask them to share it with you.
	{:else}
		The server hit an error ({error.status}). Try again, or reload the page.
	{/if}
</p>
<div class="actions">
	{#if !missing && !barred && onretry}
		<button class="btn primary" onclick={onretry}>Try again</button>
	{/if}
	<a class="btn" class:primary={missing || barred || !onretry} href={list.href}>
		Go to {list.label}
	</a>
	<a class="btn" href="/search">Search the library</a>
</div>

<style>
	.lead {
		max-width: 36rem;
		margin: 0;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		margin-top: 1.5rem;
	}
</style>
