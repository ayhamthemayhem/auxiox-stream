<script lang="ts">
	// Work page: its writers and every recording of it in the library (covers included).
	import Missing from '#lib/components/Missing.svelte';
	import PageLoading from '#lib/components/PageLoading.svelte';
	import { loadError, type LoadError } from '#lib/load-error.js';
	import PlayButton from '#lib/components/PlayButton.svelte';
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { page } from '$app/state';
	import { api, call, type Schemas } from '#lib/api/client.js';
	import BackLink from '#lib/components/BackLink.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import LinerList from '#lib/components/LinerList.svelte';
	import TrackRows from '#lib/components/TrackRows.svelte';
	import type { LinerRow } from '#lib/credits.js';
	import { count } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { player } from '#lib/stores/player.svelte.js';

	let work = $state<Schemas['WorkDetail'] | null>(null);
	let error = $state<LoadError | null>(null);
	const id = $derived(page.params.id ?? '');

	$effect(() => {
		void live.libraryVersion;
		void load(id);
	});

	async function load(workId: string) {
		error = null;
		try {
			work = await call(
				api.GET('/api/v1/library/works/{id}', { params: { path: { id: workId } } })
			);
		} catch (e) {
			work = null;
			error = loadError(e);
		}
	}

	const languages = $derived.by(() => {
		if (!work) return '';
		const names = new Intl.DisplayNames(['en'], { type: 'language' });
		return work.languages
			.map((l) => {
				try {
					return names.of(l) ?? l;
				} catch {
					return l;
				}
			})
			.join(', ');
	});
	const facts = $derived(work ? [work.type, languages].filter(Boolean) : []);
	/** Without a page to return to, the back link opens the first writer's page. */
	const writer = $derived(work?.writers.find((w) => w.artist_id));
	const playable = $derived(work?.tracks.some((t) => t.file_id) ?? false);
	/** The writers as liner-note lines: "Composer — Rhys Calder (as R. Calder)". */
	const writerRows = $derived.by<LinerRow[]>(() => {
		const rows: LinerRow[] = [];
		for (const [i, w] of (work?.writers ?? []).entries()) {
			let row = rows.find((r) => r.label === w.role_label);
			if (!row) rows.push((row = { key: w.role_label, label: w.role_label, entries: [] }));
			row.entries.push({
				key: `${w.artist_id ?? w.name}:${i}`,
				name: w.name,
				href: w.artist_id ? `/artists/${w.artist_id}` : null,
				detail: w.credited_as ? `as ${w.credited_as}` : ''
			});
		}
		return rows;
	});
	const context = $derived(work ? { label: work.title, href: `/works/${work.id}` } : null);
</script>

<PageTitle value={work?.title} />

<div class="page">
	<BackLink
		href={writer ? `/artists/${writer.artist_id}` : '/albums'}
		label={writer?.name ?? 'Albums'}
		back
	/>
	{#if error}
		<Missing
			{error}
			what="work"
			list={{ href: '/albums', label: 'Albums' }}
			onretry={() => void load(id)}
		/>
	{:else if work}
		<header>
			<h1>{work.title}</h1>
			{#if work.disambiguation}<p class="muted">{work.disambiguation}</p>{/if}
			<p class="spec">{['Work', ...facts].join(' · ')}</p>
			{#if work.iswcs.length}<p class="small muted">ISWC {work.iswcs.join(', ')}</p>{/if}
			{#if work.tracks.length}
				<div class="actions">
					<PlayButton
						href="/works/{work.id}"
						disabled={!playable}
						onplay={() => player.play(work!.tracks, 0, context)}
					/>
					<button
						class="btn"
						onclick={() => player.shuffle(work!.tracks, context)}
						disabled={!playable}
					>
						<Icon name="shuffle" size={18} /> Shuffle
					</button>
				</div>
			{/if}
		</header>

		{#if work.writers.length}
			<section class="section" aria-labelledby="h-writers">
				<h2 id="h-writers">Written by</h2>
				<LinerList rows={writerRows} />
			</section>
		{/if}

		<section class="section" aria-labelledby="h-recordings">
			<h2 id="h-recordings">
				Recordings in the library <span class="muted small">
					{count(work.tracks.length, 'track')}
				</span>
			</h2>
			{#if work.tracks.length}
				<TrackRows tracks={work.tracks} {context} label="Recordings of {work.title}" />
			{:else}
				<p class="muted">No recordings of this work in the library.</p>
			{/if}
		</section>
	{:else}
		<PageLoading label="Loading the work" sleeve={false} />
	{/if}
</div>

<style>
	header p {
		margin: 0.4rem 0 0;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		margin-top: 1rem;
	}
	h2 .small {
		font-weight: 600;
		margin-left: 0.3rem;
	}
</style>
