<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { ApiError, api, call, type Schemas } from '#lib/api/client.js';
	import Cover from '#lib/components/Cover.svelte';
	import Credits from '#lib/components/Credits.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import { count, creditText, duration, longDuration } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';

	let album = $state<Schemas['AlbumDetail'] | null>(null);
	let release = $state<Schemas['ReleaseDetail'] | null>(null);
	let error = $state<string | null>(null);

	const id = $derived(page.params.id ?? '');
	const editionParam = $derived(page.url.searchParams.get('edition'));
	const editionId = $derived(
		editionParam ?? album?.preferred_edition_id ?? album?.editions[0]?.id ?? null
	);

	$effect(() => {
		void live.libraryVersion;
		void loadAlbum(id);
	});

	$effect(() => {
		if (editionId) void loadRelease(editionId);
	});

	async function loadAlbum(albumId: string) {
		error = null;
		try {
			album = await call(
				api.GET('/api/v1/library/release-groups/{id}', { params: { path: { id: albumId } } })
			);
		} catch (e) {
			album = null;
			error =
				e instanceof ApiError && e.status === 404
					? 'This album is no longer in the library.'
					: String(e);
		}
	}

	async function loadRelease(releaseId: string) {
		try {
			release = await call(
				api.GET('/api/v1/library/releases/{id}', { params: { path: { id: releaseId } } })
			);
		} catch {
			release = null;
		}
	}

	function pick(edition: string) {
		void goto(`?edition=${edition}`, { replace: true, reset: false });
	}

	function editionLabel(e: Schemas['Edition']) {
		const parts = [
			e.disambiguation || (e.title !== album?.title ? e.title : null),
			e.date?.slice(0, 4),
			e.format
		];
		return parts.filter(Boolean).join(' · ') || 'Edition';
	}

	const albumCredit = $derived(creditText(album?.artist_credit));
	const multiDisc = $derived((release?.media.length ?? 0) > 1);
	const types = $derived(
		[album?.primary_type, ...(album?.secondary_types ?? [])].filter(
			(t): t is string => !!t && t !== 'album'
		)
	);
	const facts = $derived.by(() => {
		if (!release) return [];
		const labels = release.labels
			.map((l) => [l.name, l.catalog_number].filter(Boolean).join(' – '))
			.filter(Boolean)
			.join(', ');
		return [
			['Released', release.date],
			['Label', labels],
			['Format', release.format],
			['Country', release.country],
			['Barcode', release.barcode],
			['Status', release.status],
			['Script', release.script],
			['Source', release.source === 'tags' ? 'File tags' : release.source]
		].filter((f): f is [string, string] => !!f[1]);
	});

	function fileSummary(t: Schemas['Track']) {
		const f = t.files[0];
		if (!f) return '';
		return [f.codec?.toUpperCase(), f.quality].filter(Boolean).join(' · ');
	}
</script>

<div class="page">
	<a class="back small muted" href="/albums"><Icon name="back" size={16} /> Albums</a>

	{#if error}
		<p class="muted">{error}</p>
	{:else if album}
		<header class="head">
			<div class="art">
				<Cover
					id={release?.cover_image_id ?? album.cover_image_id}
					title={album.title}
					size={512}
				/>
			</div>
			<div class="info">
				{#if types.length}<div class="kind small">{types.join(' · ')}</div>{/if}
				<h1>{album.title}</h1>
				<div class="artist"><Credits credit={album.artist_credit} /></div>
				<div class="meta muted small">
					{#if album.year}<span>{album.year}</span>{/if}
					{#if release}
						<span>{count(release.local_track_count, 'track')}</span>
						<span>{longDuration(release.duration_ms)}</span>
					{/if}
					{#if release?.quality ?? album.quality}<span class="badge accent">
							{release?.quality ?? album.quality}
						</span>{/if}
				</div>
				{#if album.genres.length}
					<div class="genres">
						{#each album.genres as g (g)}<span class="badge">{g}</span>{/each}
					</div>
				{/if}
			</div>
		</header>

		{#if album.editions.length > 1}
			<div class="editions" role="tablist" aria-label="Editions">
				{#each album.editions as e (e.id)}
					<button
						class="edition"
						class:selected={e.id === editionId}
						role="tab"
						aria-selected={e.id === editionId}
						onclick={() => pick(e.id)}
					>
						<span class="t">{editionLabel(e)}</span>
						<span class="small muted">
							{count(e.local_track_count, 'track')}{e.quality ? ' · ' + e.quality : ''}
						</span>
					</button>
				{/each}
			</div>
		{/if}

		{#if release}
			<div class="body">
				<section class="tracks">
					{#each release.media as medium (medium.id)}
						{#if multiDisc}
							<h3 class="disc">
								<Icon name="disc" size={16} />
								Disc {medium.position}{medium.title ? ` — ${medium.title}` : ''}
								{#if medium.format}<span class="faint small">{medium.format}</span>{/if}
							</h3>
						{/if}
						<ol class="tracklist">
							{#each medium.tracks as t (t.id)}
								{@const credit = creditText(t.artist_credit)}
								<li class:missing={!t.files.length}>
									<span class="no tabular muted">{t.number}</span>
									<span class="title">
										<span class="name">{t.title}</span>
										{#if credit && credit !== albumCredit}
											<span class="small muted"><Credits credit={t.artist_credit} /></span>
										{/if}
									</span>
									<span class="fmt small faint">{fileSummary(t)}</span>
									<span class="len tabular muted">{duration(t.length_ms)}</span>
								</li>
							{/each}
						</ol>
					{/each}
				</section>

				<aside class="card facts">
					<h2>Release</h2>
					<dl>
						{#each facts as [k, v] (k)}
							<dt>{k}</dt>
							<dd>{v}</dd>
						{/each}
					</dl>
					{#if release.local_track_count < release.track_count}
						<p class="small muted">
							{release.local_track_count} of {release.track_count} tracks are in your library.
						</p>
					{/if}
				</aside>
			</div>
		{/if}
	{:else}
		<p class="muted">Loading…</p>
	{/if}
</div>

<style>
	.back {
		display: inline-flex;
		align-items: center;
		gap: 0.2rem;
		margin-bottom: 1.25rem;
		font-weight: 600;
	}
	.head {
		display: grid;
		grid-template-columns: minmax(180px, 260px) 1fr;
		gap: 2rem;
		align-items: end;
	}
	.kind {
		text-transform: uppercase;
		letter-spacing: 0.08em;
		font-weight: 700;
		color: var(--accent);
		margin-bottom: 0.4rem;
	}
	h1 {
		font-size: clamp(1.6rem, 3.2vw, 2.6rem);
	}
	.artist {
		font-size: 1.1rem;
		font-weight: 600;
		margin-top: 0.4rem;
	}
	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 0.9rem;
		align-items: center;
		margin-top: 0.8rem;
	}
	.genres {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		margin-top: 0.8rem;
	}
	.editions {
		display: flex;
		gap: 0.6rem;
		overflow-x: auto;
		margin: 1.75rem 0 0.25rem;
		padding-bottom: 0.25rem;
	}
	.edition {
		display: grid;
		gap: 0.1rem;
		text-align: left;
		padding: 0.55rem 0.9rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border);
		background: var(--bg-elev);
		cursor: pointer;
		flex-shrink: 0;
	}
	.edition .t {
		font-weight: 650;
		font-size: 0.9rem;
	}
	.edition.selected {
		border-color: var(--accent);
		box-shadow: 0 0 0 3px var(--accent-soft);
	}
	.body {
		display: grid;
		grid-template-columns: 1fr 300px;
		gap: 2rem;
		margin-top: 1.75rem;
		align-items: start;
	}
	.disc {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		font-size: 0.95rem;
		margin: 1.25rem 0 0.4rem;
		color: var(--fg-muted);
	}
	.disc:first-child {
		margin-top: 0;
	}
	.tracklist {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.tracklist li {
		display: grid;
		grid-template-columns: 2.5rem 1fr auto 3.5rem;
		gap: 0.75rem;
		align-items: center;
		padding: 0.55rem 0.5rem;
		border-radius: var(--radius-sm);
	}
	.tracklist li:hover {
		background: var(--bg-hover);
	}
	.tracklist li.missing {
		opacity: 0.45;
	}
	.no {
		text-align: right;
	}
	.title {
		display: grid;
		min-width: 0;
	}
	.name {
		font-weight: 550;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.len {
		text-align: right;
	}
	.facts h2 {
		font-size: 1rem;
		margin-bottom: 0.75rem;
	}
	dl {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 0.45rem 1rem;
		margin: 0;
		font-size: 0.9rem;
	}
	dt {
		color: var(--fg-muted);
	}
	dd {
		margin: 0;
		overflow-wrap: anywhere;
	}

	@media (max-width: 1000px) {
		.body {
			grid-template-columns: 1fr;
		}
	}
	@media (max-width: 760px) {
		.head {
			grid-template-columns: 1fr;
			gap: 1.25rem;
		}
		.art {
			max-width: 280px;
		}
		.tracklist li {
			grid-template-columns: 2rem 1fr 3rem;
		}
		.fmt {
			display: none;
		}
	}
</style>
