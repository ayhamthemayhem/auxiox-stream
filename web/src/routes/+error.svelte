<script lang="ts">
	// A route that does not exist, or a page that failed to load: the house title and spec
	// line, what happened in plain words, and the ways back.
	import { page } from '$app/state';
	import PageTitle from '#lib/components/PageTitle.svelte';

	const missing = $derived(page.status === 404);
</script>

<PageTitle value={missing ? 'Not found' : 'Something went wrong'} />

<div class="page">
	<header class="page-head">
		<div>
			<h1>{missing ? 'Nothing here' : 'Something went wrong'}</h1>
			<p class="spec tabular">{page.status} · {page.url.pathname}</p>
		</div>
	</header>
	<p class="lead muted">
		{#if missing}
			There's no page at this address. The link may be old, or the page may have moved.
		{:else}
			{page.error?.message ?? 'The page could not be shown.'} Reload to try again.
		{/if}
	</p>
	<div class="actions">
		<a class="btn primary" href="/">Go to Home</a>
		<a class="btn" href="/search">Search the library</a>
	</div>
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
