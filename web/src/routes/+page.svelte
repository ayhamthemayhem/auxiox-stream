<script lang="ts">
	// Home: back to listening first: what was playing, the listener's playlists, what is new,
	// or the whole library shuffled. The library's own facts are for admins, in one line.
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { api, call, type Schemas } from '#lib/api/client.js';
	import AlbumCard from '#lib/components/AlbumCard.svelte';
	import Cover from '#lib/components/Cover.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import JobProgress from '#lib/components/JobProgress.svelte';
	import LoadFailed from '#lib/components/LoadFailed.svelte';
	import PlaylistCard from '#lib/components/PlaylistCard.svelte';
	import { bytes, count, longDuration, relativeTime } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { playlists } from '#lib/stores/playlists.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';
	import { toast } from '#lib/stores/toast.svelte.js';
	import { listedTrack } from '#lib/play.js';
	import { loadError, plainError, type LoadError } from '#lib/load-error.js';

	let stats = $state<Schemas['LibraryStats'] | null>(null);
	let recent = $state<Schemas['AlbumCard'][]>([]);
	let toReview = $state(0);
	let failed = $state<LoadError | null>(null);

	$effect(() => {
		void live.libraryVersion;
		void load();
	});

	async function load() {
		try {
			const [s, r] = await Promise.all([
				call(api.GET('/api/v1/library/stats')),
				call(
					api.GET('/api/v1/library/release-groups', {
						params: { query: { sort: 'added', limit: 12 } }
					})
				)
			]);
			stats = s;
			recent = r.items;
			failed = null;
		} catch (e) {
			failed = loadError(e);
			return;
		}
		if (session.isAdmin)
			toReview = (await call(api.GET('/api/v1/review/progress')).catch(() => null))?.review ?? 0;
	}

	// Shuffle the library: every track with a file (up to 5,000), in random order.
	let shuffling = $state(false);
	async function shuffleAll() {
		shuffling = true;
		try {
			const tracks: Schemas['TrackItem'][] = [];
			let cursor: string | null = null;
			do {
				const page: Schemas['TrackPage'] = await call(
					api.GET('/api/v1/library/tracks', {
						params: { query: { limit: 500, ...(cursor ? { cursor } : {}) } }
					})
				);
				tracks.push(...page.items);
				cursor = page.next_cursor ?? null;
			} while (cursor && tracks.length < 5000);
			player.shuffle(tracks.map(listedTrack), { label: 'The whole library', href: '/tracks' });
		} catch (e) {
			toast.show(`Couldn't shuffle the library. ${plainError(loadError(e))}`);
		} finally {
			shuffling = false;
		}
	}

	const greeting = $derived.by(() => {
		const h = new Date().getHours();
		return h < 5
			? 'Good night'
			: h < 12
				? 'Good morning'
				: h < 18
					? 'Good afternoon'
					: 'Good evening';
	});

	/** A queue restored from last time and not playing: offer to carry on. */
	const resume = $derived(player.current && !player.playing ? player.current : null);
</script>

<PageTitle value="Home" />

<div class="page">
	<div class="page-head">
		<div>
			<h1>{greeting}, {session.me?.display_name}</h1>
			{#if stats}
				<p class="spec tabular">
					{count(stats.albums, 'album')} · {count(stats.own_artists, 'artist')} · {count(
						stats.tracks,
						'track'
					)} · {longDuration(stats.total_duration_ms)}
				</p>
			{/if}
		</div>
		{#if (stats && stats.tracks > 0) || failed}
			<div class="shuf">
				<button
					class="btn play"
					onclick={shuffleAll}
					disabled={shuffling || !!failed}
					aria-describedby={failed ? 'shuffle-why' : undefined}
				>
					<Icon name="shuffle" size={18} />
					{shuffling ? 'Shuffling…' : 'Shuffle the library'}
				</button>
				{#if failed}
					<span id="shuffle-why" class="small muted">Back once the server answers</span>
				{/if}
			</div>
		{/if}
	</div>

	{#if failed}
		<LoadFailed what="what’s new" error={failed} onretry={load} />
	{/if}

	{#if live.activeJobs.length}
		<div class="card jobs"><JobProgress /></div>
	{/if}

	{#if stats && stats.files === 0 && !live.activeJobs.length}
		<div class="card empty">
			<h2>Your library is empty</h2>
			<p class="muted">
				{#if session.isAdmin}
					Add the folders that hold your music to <code>library.paths</code> in
					<code>auxiox.toml</code>, restart the server, then rescan from
					<a class="link" href="/admin">Administration</a>.
				{:else}
					An administrator needs to add music folders to the server.
				{/if}
			</p>
		</div>
	{/if}

	{#if resume}
		<section class="section resume" aria-labelledby="resume-h">
			<h2 id="resume-h">Pick up where you left off</h2>
			<div class="card carry">
				<span class="art">
					<Cover id={resume.cover_image_id} title={resume.release_title} size={128} />
				</span>
				<span class="txt">
					<span class="name">{resume.title}</span>
					<span class="small muted">
						{resume.artist_credit ?? ''}{player.context ? ` · from ${player.context.label}` : ''}
					</span>
					<span class="small muted tabular">
						Track {player.index + 1} of {player.queue.length}
					</span>
				</span>
				<button class="btn play" onclick={() => player.toggle()}>
					<Icon name="playSolid" size={16} /> Play
				</button>
			</div>
		</section>
	{/if}

	{#if playlists.mine.length}
		<section class="section">
			<div class="row">
				<h2>Your playlists</h2>
				<a class="link small muted" href="/playlists">All playlists</a>
			</div>
			<div class="grid">
				{#each playlists.mine.slice(0, 6) as p (p.id)}<PlaylistCard playlist={p} />{/each}
			</div>
		</section>
	{/if}

	{#if recent.length}
		<section class="section">
			<div class="row">
				<h2>Recently added</h2>
				<a class="link small muted" href="/albums?sort=added">All albums</a>
			</div>
			<div class="grid">
				{#each recent as album (album.id)}
					<AlbumCard {album} />
				{/each}
			</div>
		</section>
	{/if}

	{#if session.isAdmin && stats && stats.files > 0}
		<p class="facts small muted tabular">
			<span>
				{stats.files.toLocaleString()} files{stats.files !== stats.tracks
					? ` for ${count(stats.tracks, 'track')}`
					: ''} · {bytes(stats.total_size_bytes)}
			</span>
			<span>last full scan {relativeTime(stats.last_scan_at)}</span>
			{#if stats.pending_analysis > 0}
				<span>{count(stats.pending_analysis, 'file')} waiting for analysis</span>
			{/if}
			{#if toReview}
				<a class="link" href="/review">{count(toReview, 'album')} to review</a>
			{/if}
			<a class="link" href="/admin">Administration</a>
		</p>
	{/if}
</div>

<style>
	.shuf {
		display: grid;
		justify-items: end;
		gap: 0.35rem;
	}
	.jobs {
		margin-bottom: 1rem;
		padding-top: 0.5rem;
		padding-bottom: 0.5rem;
	}
	.empty {
		max-width: 640px;
	}
	.empty p {
		margin-bottom: 0;
	}
	code {
		background: var(--bg-sunken);
		padding: 0.1rem 0.35rem;
		border-radius: var(--r-xs);
	}
	.row {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		margin-bottom: 0.9rem;
	}
	/* The library's facts for admins: one catalogue line at the foot of the page. */
	.facts {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem 1.5rem;
		margin: 3rem 0 0;
		padding-top: 0.9rem;
		border-top: 1px solid var(--rule);
	}
	.carry {
		display: grid;
		grid-template-columns: 64px minmax(0, 1fr) auto;
		align-items: center;
		gap: 1rem;
		max-width: 640px;
		padding: 0.75rem;
	}
	.txt {
		display: grid;
		min-width: 0;
	}
	.name {
		font-weight: 650;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
