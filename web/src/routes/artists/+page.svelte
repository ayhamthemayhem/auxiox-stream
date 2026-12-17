<script lang="ts">
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, call, type Schemas } from '#lib/api/client.js';
	import Cover from '#lib/components/Cover.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import LoadMore from '#lib/components/LoadMore.svelte';
	import { count } from '#lib/format.js';
	import { Paged } from '#lib/paged.svelte.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { stats } from '#lib/stores/stats.svelte.js';

	// Artists with music of their own by default; "Everyone credited" adds people who are
	// only in the credits (session players, engineers). Letters go by sort name.
	type Who = 'own' | 'all';
	const LETTERS = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ', '#'];
	const who = $derived<Who>(page.url.searchParams.get('who') === 'all' ? 'all' : 'own');
	const letter = $derived(LETTERS.find((l) => l === page.url.searchParams.get('letter')) ?? '');

	function href(next: { who?: Who; letter?: string }) {
		const l = next.letter ?? letter;
		const parts = [
			(next.who ?? who) === 'all' ? 'who=all' : '',
			l ? `letter=${encodeURIComponent(l)}` : ''
		].filter(Boolean);
		return parts.length ? `/artists?${parts.join('&')}` : '/artists';
	}

	const list = new Paged<Schemas['ArtistCard']>((cursor) =>
		call(
			api.GET('/api/v1/library/artists', {
				params: {
					query: { limit: 100, who, ...(letter ? { letter } : {}), ...(cursor ? { cursor } : {}) }
				}
			})
		)
	);

	/** Names that more than one artist goes by: each says where it comes from. */
	const shared = $derived(
		list.items.map((a) => a.name).filter((name, i, names) => names.indexOf(name) !== i)
	);

	$effect(() => {
		void stats.refresh(live.libraryVersion);
	});

	/** Letters some name starts with; the rest of the strip is dimmed (null: not known yet). */
	let filled = $state<string[] | null>(null);
	$effect(() => {
		void live.libraryVersion;
		const w = who;
		call(api.GET('/api/v1/library/artists/letters', { params: { query: { who: w } } }))
			.then((l) => {
				if (w === who) filled = l;
			})
			// Without the answer every letter stays a link.
			.catch(() => (filled = null));
	});

	$effect(() => {
		void live.libraryVersion;
		void who;
		void letter;
		// untrack: reset() reads the list state it writes; the effect must not depend on it.
		untrack(() => void list.reset());
	});
</script>

<PageTitle value="Artists" />

<div class="page">
	<div class="page-head">
		<div>
			<h1>Artists</h1>
			<p class="spec">
				{who === 'own'
					? stats.value
						? `${count(stats.value.own_artists, 'artist')} with albums or tracks of their own`
						: 'With albums or tracks of their own'
					: stats.value
						? `${count(stats.value.artists, 'name')}, credited people included`
						: 'Credited people included'} · by surname
			</p>
		</div>
		<label class="show small muted">
			Show
			<select
				class="input"
				value={who}
				onchange={(e) =>
					goto(href({ who: e.currentTarget.value as Who }), { replace: true, reset: false })}
			>
				<option value="own">Artists</option>
				<option value="all">Everyone credited</option>
			</select>
		</label>
	</div>
	<nav class="letters" aria-label="Names starting with">
		<a href={href({ letter: '' })} aria-current={letter ? undefined : 'page'}>All</a>
		{#each LETTERS as l (l)}
			{#if filled && !filled.includes(l) && letter !== l}
				<span class="empty" title={l === '#' ? 'No other names' : `No names start with ${l}`}>
					{l}
				</span>
			{:else}
				<a
					href={href({ letter: l })}
					aria-current={letter === l ? 'page' : undefined}
					aria-label={l === '#' ? 'Other characters' : undefined}
				>
					{l}
				</a>
			{/if}
		{/each}
	</nav>
	{#if list.done && !list.items.length && !list.error}
		<p class="muted">
			{#if letter}
				No {who === 'own' ? 'artists' : 'names'} under {letter === '#'
					? 'other characters'
					: letter}.
				{#if who === 'own'}<a class="link" href={href({ who: 'all' })}>
						Include everyone credited
					</a>{/if}
			{:else if who === 'own'}
				No artists yet.
				<a class="link" href={href({ who: 'all' })}>Show everyone credited</a>
			{:else}
				No artists yet.
			{/if}
		</p>
	{/if}
	<div class="artists">
		{#each list.items as a (a.id)}
			<a class="artist" href="/artists/{a.id}">
				<div class="pic"><Cover id={a.image_id} title={a.name} size={128} person /></div>
				<div class="meta">
					<div class="name">{a.name}</div>
					<div class="small muted">
						{a.album_count > 0
							? count(a.album_count, 'album')
							: a.track_count > 0
								? count(a.track_count, 'track')
								: a.credited_album_count > 0
									? `Credited on ${count(a.credited_album_count, 'album')}`
									: 'In the credits'}
					</div>
					{#if a.disambiguation}
						<div class="small faint dis">{a.disambiguation}</div>
					{:else if shared.includes(a.name) && a.from_tags}
						<div class="small faint dis">From file tags</div>
					{/if}
				</div>
			</a>
		{/each}
	</div>
	<LoadMore more={() => list.more()} done={list.done} loading={list.loading} />
	{#if list.error}
		<LoadFailed what="the artists" error={list.error} onretry={() => list.retry()} />
	{/if}
</div>

<style>
	.show {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	.show select {
		width: auto;
	}
	.letters {
		display: flex;
		flex-wrap: wrap;
		gap: 0.125rem;
		margin: 0 0 1.25rem;
	}
	.letters a,
	.letters .empty {
		display: grid;
		place-items: center;
		min-width: 1.9rem;
		height: 1.9rem;
		padding: 0 0.35rem;
		font-size: 0.78rem;
		font-weight: 600;
		color: var(--fg);
		font-variant-numeric: tabular-nums;
	}
	.letters .empty {
		color: var(--fg-faint);
		font-weight: 400;
		cursor: default;
	}
	.letters a:hover {
		color: var(--fg);
		background: var(--bg-hover);
	}
	.letters a[aria-current='page'] {
		color: var(--fg);
		background: var(--bg-lift);
		box-shadow: inset 0 -2px 0 var(--fg);
	}
	@media (max-width: 760px) {
		/* One scrolling row; the right edge fades to say there is more. */
		.letters {
			flex-wrap: nowrap;
			overflow-x: auto;
			scrollbar-width: none;
			margin-inline: -1rem;
			padding-inline: 1rem 2.5rem;
			mask-image: linear-gradient(to right, #000 calc(100% - 2.5rem), transparent);
		}
		.letters a,
		.letters .empty {
			flex: none;
			min-width: 2.75rem;
			height: 2.75rem;
		}
	}
	.artists {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
		gap: 0.25rem 1rem;
	}
	.artist {
		display: flex;
		align-items: center;
		gap: 0.85rem;
		padding: 0.5rem;
		border-radius: var(--radius);
		min-width: 0;
	}
	.artist:hover {
		background: var(--bg-hover);
	}
	.pic {
		width: 52px;
		flex-shrink: 0;
	}
	.meta {
		min-width: 0;
	}
	.dis {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.name {
		font-weight: 650;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
