<script lang="ts">
	// Search page (§6.10): everything grouped by type, best group first. Field filters
	// (`artist:`, `year:1970..1979`, `role:producer`, …) are parsed by the server.
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { ApiError, searchLibrary, type Schemas } from '#lib/api/client.js';
	import Cover from '#lib/components/Cover.svelte';
	import { groupLabel, hitHref } from '#lib/search.js';

	const urlQuery = $derived(page.url.searchParams.get('q') ?? '');
	let q = $state(untrack(() => urlQuery));
	let groups = $state<Schemas['SearchGroup'][]>([]);
	let searched = $state<string | null>(null);
	let error = $state<string | null>(null);
	let timer: ReturnType<typeof setTimeout> | undefined;
	let controller: AbortController | null = null;
	let input: HTMLInputElement | undefined = $state();
	/** The query this page put in the URL itself (the input may already be ahead of it). */
	let pushed: string | null = null;

	// The URL is the source of truth (back/forward, links from the search box).
	$effect(() => {
		const text = urlQuery;
		untrack(() => {
			if (text !== pushed && text !== q.trim()) q = text;
			pushed = null;
			void run(text);
		});
	});

	$effect(() => {
		input?.focus();
	});

	async function run(text: string) {
		controller?.abort();
		if (!text.trim()) {
			groups = [];
			searched = null;
			return;
		}
		const c = new AbortController();
		controller = c;
		try {
			const res = await searchLibrary(text.trim(), 20, c.signal);
			if (c.signal.aborted) return;
			groups = res.groups;
			error = null;
		} catch (e) {
			if (c.signal.aborted) return;
			groups = [];
			error = e instanceof ApiError ? e.message : 'Search failed';
		}
		searched = text.trim();
	}

	function oninput() {
		clearTimeout(timer);
		timer = setTimeout(() => {
			const text = q.trim();
			pushed = text;
			void goto(text ? `/search?q=${encodeURIComponent(text)}` : '/search', {
				replace: true,
				reset: false
			});
		}, 120);
	}

	const total = $derived(groups.reduce((n, g) => n + g.hits.length, 0));
</script>

<svelte:head>
	<title>{urlQuery ? `${urlQuery} · Search` : 'Search'} · Auxiox</title>
</svelte:head>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Search</h1>
			<p class="spec">Artists, albums, tracks, people, works, labels and studios</p>
		</div>
	</div>
	<form role="search" onsubmit={(e) => e.preventDefault()}>
		<label class="sr-only" for="search-page-input">Search the library</label>
		<input
			id="search-page-input"
			bind:this={input}
			class="input big"
			type="search"
			placeholder="A name, a title or a credit"
			autocomplete="off"
			spellcheck="false"
			bind:value={q}
			{oninput}
		/>
	</form>
	<p class="small muted hint">
		Filters: <code>artist:</code> <code>album:</code> <code>year:1970..1979</code>
		<code>label:</code> <code>role:producer</code> <code>genre:</code> <code>format:dsd</code>
		<code>quality:hires</code>
	</p>

	{#if error}<p class="error" role="alert">{error}</p>{/if}
	<p class="sr-only" role="status">
		{searched ? `${total} results for ${searched}` : ''}
	</p>
	{#if searched && !total && !error}
		<p class="muted">Nothing found for “{searched}”.</p>
	{/if}

	{#each groups as g (g.type)}
		<section class="section" aria-labelledby="g-{g.type}">
			<h2 id="g-{g.type}">{groupLabel(g.type)}</h2>
			<ul class="hits">
				{#each g.hits as hit (hit.id)}
					<li>
						<a class="hit" href={hitHref(g.type, hit)}>
							<span class="pic">
								<Cover
									id={hit.image_id}
									title={hit.name}
									size={64}
									person={g.type === 'artist' || g.type === 'person'}
								/>
							</span>
							<span class="txt">
								<span class="name">{hit.name}</span>
								{#if hit.subtitle}<span class="small muted">{hit.subtitle}</span>{/if}
							</span>
						</a>
					</li>
				{/each}
			</ul>
		</section>
	{/each}
</div>

<style>
	.big {
		font-size: 1.05rem;
		padding: 0.75rem 1rem;
		border-radius: 0;
		max-width: 640px;
	}
	.hint {
		margin: 0.6rem 0 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		align-items: center;
	}
	code {
		font-family: var(--mono);
		font-size: 0.85em;
		background: var(--bg-sunken);
		padding: 0.05rem 0.35rem;
		border-radius: 0;
	}
	.hits {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
		gap: 0.4rem 1rem;
	}
	.hit {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		padding: 0.4rem 0.5rem;
		border-radius: var(--radius-sm);
		min-width: 0;
	}
	.hit:hover,
	.hit:focus-visible {
		background: var(--bg-hover);
	}
	.hit:focus-visible {
		outline: 2px solid var(--focus);
	}
	.pic {
		width: 44px;
		flex-shrink: 0;
	}
	.txt {
		display: grid;
		min-width: 0;
	}
	.name {
		font-weight: 600;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
