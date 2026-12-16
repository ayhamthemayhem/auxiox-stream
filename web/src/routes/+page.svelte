<script lang="ts">
	import { api, call, type Schemas } from '#lib/api/client.js';
	import AlbumCard from '#lib/components/AlbumCard.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import JobProgress from '#lib/components/JobProgress.svelte';
	import { bytes, longDuration, relativeTime } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';

	let stats = $state<Schemas['LibraryStats'] | null>(null);
	let recent = $state<Schemas['AlbumCard'][]>([]);
	let scanning = $state(false);

	$effect(() => {
		void live.libraryVersion;
		void load();
	});

	async function load() {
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
	}

	async function rescan() {
		scanning = true;
		try {
			await call(api.POST('/api/v1/admin/scans', { body: { force: false } }));
		} finally {
			setTimeout(() => (scanning = false), 1500);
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
</script>

<div class="page">
	<div class="page-head">
		<div>
			<h1>{greeting}, {session.me?.display_name}</h1>
			{#if stats}
				<p class="muted lead">
					{stats.albums.toLocaleString()} albums · {stats.artists.toLocaleString()} artists ·
					{stats.tracks.toLocaleString()} tracks
				</p>
			{/if}
		</div>
		{#if session.isAdmin}
			<button class="btn" onclick={rescan} disabled={scanning}>
				<Icon name="refresh" size={18} /> Rescan library
			</button>
		{/if}
	</div>

	{#if live.activeJobs.length}
		<div class="card jobs"><JobProgress /></div>
	{/if}

	{#if stats && stats.files === 0 && !live.activeJobs.length}
		<div class="card empty">
			<h2>Your library is empty</h2>
			<p class="muted">
				{#if session.isAdmin}
					Add the folders that hold your music to <code>library.paths</code> in
					<code>auxiox.toml</code>, restart the server, then rescan. See
					<a class="link" href="/admin">Admin</a> for the current paths.
				{:else}
					An administrator needs to add music folders to the server.
				{/if}
			</p>
		</div>
	{/if}

	{#if recent.length}
		<section class="section">
			<div class="row">
				<h2>Recently added</h2>
				<a class="link small muted" href="/albums?sort=added">See all</a>
			</div>
			<div class="grid">
				{#each recent as album (album.id)}
					<AlbumCard {album} />
				{/each}
			</div>
		</section>
	{/if}

	{#if stats && stats.files > 0}
		<section class="section">
			<h2>Library</h2>
			<p class="stats">
				<span><b>{longDuration(stats.total_duration_ms)}</b> of music</span>
				<span><b>{bytes(stats.total_size_bytes)}</b> on disk</span>
				<span><b>{stats.files.toLocaleString()}</b> files</span>
				<span>last full scan <b>{relativeTime(stats.last_scan_at)}</b></span>
				{#if stats.pending_analysis > 0}
					<span><b>{stats.pending_analysis.toLocaleString()}</b> files waiting for analysis</span>
				{/if}
			</p>
		</section>
	{/if}
</div>

<style>
	.lead {
		margin: 0.35rem 0 0;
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
		font-family: var(--mono);
		font-size: 0.88em;
		background: var(--bg-sunken);
		padding: 0.1rem 0.35rem;
		border-radius: 0;
	}
	.row {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		margin-bottom: 0.9rem;
	}
	/* The library's facts, set like the catalogue line on a sleeve. */
	.stats {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 2.25rem;
		margin: 0;
		padding-top: 0.9rem;
		border-top: 1px solid var(--rule);
		color: var(--fg-muted);
	}
	.stats b {
		color: var(--fg);
		font-weight: 600;
	}
</style>
