<script lang="ts">
	// Search page (§6.10): the best hit on top, then everything grouped by type in one
	// fixed order. Field filters
	// (`artist:`, `year:1970..1979`, `role:producer`, …) are parsed by the server.
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { tick, untrack } from 'svelte';
	import { MediaQuery } from 'svelte/reactivity';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { searchLibrary, type Schemas } from '#lib/api/client.js';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import { loadError, type LoadError } from '#lib/load-error.js';
	import Cover from '#lib/components/Cover.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import { canPlayHit, playHit } from '#lib/play.js';
	import { groupLabel, hitHref, hitKind, hitWhy, inOrder, topHit } from '#lib/search.js';

	const urlQuery = $derived(page.url.searchParams.get('q') ?? '');
	let q = $state(untrack(() => urlQuery));
	let groups = $state<Schemas['SearchGroup'][]>([]);
	let searched = $state<string | null>(null);
	let error = $state<LoadError | null>(null);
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
			// The last results stay, dimmed, so the page doesn't go blank on a blip.
			error = loadError(e);
			return;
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
	const ordered = $derived(inOrder(groups));
	const top = $derived(topHit(groups));

	// Filter chips put their token at the end of the query. An open one (`artist:`) waits
	// for its value; a complete one searches right away. The range in `year:` comes selected,
	// ready to type over.
	const FILTERS = [
		'artist:',
		'year:1970..1979',
		'role:producer',
		'album:',
		'label:',
		'genre:',
		'format:dsd',
		'quality:hires'
	];
	/** Three filters to start; "More filters" shows the rest. Phones fold them all into one
	 *  button once there is something typed, so the results come up the screen. */
	let allFilters = $state(false);
	const phone = new MediaQuery('max-width: 760px');
	const folded = $derived(phone.current && !!q.trim() && !allFilters);
	const chips = $derived(folded ? [] : allFilters ? FILTERS : FILTERS.slice(0, 3));

	function addFilter(token: string) {
		const base = q.trimEnd();
		q = base ? `${base} ${token}` : token;
		const el = input;
		if (!el) return;
		el.focus();
		const end = q.length;
		const range = token.startsWith('year:') ? end - '1970..1979'.length : end;
		void tick().then(() => el.setSelectionRange(range, end));
		if (!token.endsWith(':')) oninput();
	}
</script>

<PageTitle value={urlQuery ? `“${urlQuery}” · Search` : 'Search'} />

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
	<div class="small muted hint" role="group" aria-label="Add a filter">
		{#if !folded}<span aria-hidden="true">Filters:</span>{/if}
		{#each chips as f (f)}
			<button type="button" class="chip" onclick={() => addFilter(f)}>{f}</button>
		{/each}
		<button
			type="button"
			class="more"
			aria-expanded={allFilters}
			onclick={() => (allFilters = !allFilters)}
		>
			{allFilters ? 'Fewer filters' : folded ? 'Filters' : 'More filters'}
		</button>
	</div>

	{#if error}
		<LoadFailed heading="Couldn’t search." {error} onretry={() => run(urlQuery)} />
	{/if}
	<p class="sr-only" role="status">
		{searched ? `${total} results for ${searched}` : ''}
	</p>
	{#if searched && !total && !error}
		<div class="none">
			<p>Nothing found for “{searched}”.</p>
			<p class="small muted">
				Check the spelling, or try fewer words: a surname, or one word of the title. A filter like
				<code>artist:</code> or <code>year:</code> narrows a search that finds too much, not too little.
			</p>
		</div>
	{:else if !urlQuery && !error}
		<div class="none">
			<p class="small muted">
				Type a name, a title or a credit: a producer finds what they produced, a studio what was
				recorded there.
				<span class="keys"><kbd>/</kbd> comes back here from anywhere.</span>
			</p>
			<p class="small browse">
				Or browse <a class="link" href="/albums">albums</a>,
				<a class="link" href="/artists">artists</a>, <a class="link" href="/tracks">tracks</a> and
				<a class="link" href="/playlists">playlists</a>.
			</p>
		</div>
	{/if}

	{#snippet row(type: string, hit: Schemas['SearchHit'], kind: string | null = null)}
		<li class:playable={canPlayHit(type, hit)}>
			<a class="hit" href={hitHref(type, hit)}>
				<span class="pic">
					<Cover
						id={hit.image_id}
						title={hit.name}
						size={64}
						person={type === 'artist' || type === 'person'}
					/>
				</span>
				<span class="txt">
					<span class="name">{hit.name}</span>
					{#if kind || hit.subtitle}
						<span class="small muted">{[kind, hit.subtitle].filter(Boolean).join(' · ')}</span>
					{/if}
					{#if hitWhy(type, hit)}<span class="why small faint">{hitWhy(type, hit)}</span>{/if}
				</span>
			</a>
			{#if canPlayHit(type, hit)}
				<button
					class="play-sq"
					onclick={() => void playHit(type, hit)}
					aria-label="Play {hit.name}"
				>
					<Icon name="playSolid" size={14} />
				</button>
			{/if}
		</li>
	{/snippet}

	<div class="found" class:stale={!!error}>
		{#if top}
			<section class="section" aria-labelledby="g-top">
				<h2 id="g-top">Top result</h2>
				<ul class="hits top">{@render row(top.type, top.hit, hitKind(top.type))}</ul>
			</section>
		{/if}

		{#each ordered as g (g.type)}
			<section class="section" aria-labelledby="g-{g.type}">
				<h2 id="g-{g.type}">{groupLabel(g.type)}</h2>
				<ul class="hits">
					{#each g.hits as hit (hit.id)}{@render row(g.type, hit)}{/each}
				</ul>
			</section>
		{/each}
	</div>
</div>

<style>
	/* Touch screens have no keys to press. */
	@media (hover: none) {
		.keys {
			display: none;
		}
	}
	/* Results from before a failed search: still there, plainly not current. */
	.stale {
		opacity: 0.55;
	}
	.big {
		font-size: 1.1rem;
		padding: 0.75rem 1rem;
		border-radius: var(--r-lg);
		max-width: 640px;
	}
	.hint {
		margin: 0.6rem 0 1rem;
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		align-items: center;
	}
	.chip {
		font-family: var(--mono);
		font-size: 0.78rem;
		color: var(--fg-muted);
		background: var(--bg-sunken);
		border: 1px solid transparent;
		border-radius: var(--r-full);
		padding: 0.15rem 0.45rem;
		cursor: pointer;
	}
	.chip:hover {
		color: var(--fg);
		border-color: var(--control-border);
	}
	.more {
		background: none;
		border: 0;
		padding: 0.15rem 0.3rem;
		color: var(--fg-muted);
		font-size: 0.78rem;
		font-weight: 600;
		text-decoration: underline;
		text-decoration-color: color-mix(in srgb, currentColor 35%, transparent);
		text-underline-offset: 0.2em;
		cursor: pointer;
	}
	.more:hover {
		color: var(--fg);
	}
	@media (pointer: coarse) {
		.chip,
		.more {
			min-height: 2.75rem;
			padding-inline: 0.7rem;
		}
	}
	.none {
		display: grid;
		gap: 0.5rem;
		max-width: 40rem;
		margin-top: 1.5rem;
	}
	.none p {
		margin: 0;
	}
	.none kbd {
		padding: 0 0.3rem;
		border: 1px solid var(--fg-faint);
		font: inherit;
		font-weight: 600;
	}
	.hits {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
		gap: 0.4rem 1rem;
	}
	.hits li {
		display: flex;
		align-items: center;
		min-width: 0;
	}
	.hits li .hit {
		flex: 1;
	}
	/* Starts playback without opening the hit: neutral ink, so violet stays with what is
	   playing. */
	.play-sq {
		flex: none;
		display: grid;
		place-items: center;
		width: 36px;
		height: 36px;
		border: 0;
		border-radius: 50%;
		background: var(--bg-lift);
		color: var(--fg);
		cursor: pointer;
		opacity: 0;
		transition: opacity 0.15s;
	}
	.hits li:hover .play-sq,
	.play-sq:focus-visible {
		opacity: 1;
	}
	.play-sq:hover {
		background: var(--primary-bg);
		color: var(--primary-fg);
	}
	@media (hover: none) {
		.play-sq {
			opacity: 1;
			width: 44px;
			height: 44px;
		}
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
	.top .pic {
		width: 64px;
	}
	.top .name {
		font-size: 1.1rem;
	}
	.txt {
		display: grid;
		min-width: 0;
	}
	/* Long names wrap to a second line before they are cut. */
	.name {
		display: -webkit-box;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		overflow: hidden;
		font-weight: 600;
		overflow-wrap: anywhere;
	}
	.txt .small {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
