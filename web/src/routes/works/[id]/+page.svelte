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
	import { count, duration } from '#lib/format.js';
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
		</header>

		{#if work.writers.length}
			<section class="section" aria-labelledby="h-writers">
				<h2 id="h-writers">Written by</h2>
				<ul class="writers">
					{#each work.writers as w, i (i)}
						<li>
							<span class="role">{w.role_label}</span>
							<span class="faint">—</span>
							<a class="link" href="/artists/{w.artist_id}">{w.name}</a>
							{#if w.credited_as}<span class="muted small">(as {w.credited_as})</span>{/if}
						</li>
					{/each}
				</ul>
			</section>
		{/if}

		<section class="section" aria-labelledby="h-recordings">
			<div class="head">
				<h2 id="h-recordings">
					Recordings in the library <span class="muted small">
						{count(work.tracks.length, 'track')}
					</span>
				</h2>
				<PlayButton
					href="/works/{work.id}"
					label="Play all"
					disabled={!playable}
					onplay={() =>
						player.play(work!.tracks, 0, { label: work!.title, href: `/works/${work!.id}` })}
				/>
			</div>
			<ol class="recs">
				{#each work.tracks as t, i (t.track_id)}
					<li>
						<button
							class="btn ghost small"
							disabled={!t.file_id}
							onclick={() =>
								player.playOrToggle(work!.tracks, i, {
									label: work!.title,
									href: `/works/${work!.id}`
								})}
							aria-label="Play {t.title}"
						>
							<Icon name="playSolid" size={13} />
						</button>
						<span class="t">
							<a class="link" href="/releases/{t.release_id}#track-{t.track_id}">{t.title}</a>
							<span class="small muted">{t.artist_credit ?? ''}</span>
						</span>
						<span class="small muted tabular">{duration(t.length_ms)}</span>
					</li>
				{:else}
					<li class="muted">No recordings of this work in the library.</li>
				{/each}
			</ol>
		</section>
	{:else}
		<PageLoading label="Loading the work" sleeve={false} />
	{/if}
</div>

<style>
	header p {
		margin: 0.4rem 0 0;
	}
	.writers,
	.recs {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.3rem;
	}
	.role {
		font-weight: 650;
	}
	.head {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 1rem;
		flex-wrap: wrap;
		margin-bottom: 0.9rem;
	}
	.recs li {
		display: flex;
		align-items: center;
		gap: 0.6rem;
	}
	.t {
		display: grid;
		flex: 1;
		min-width: 0;
	}
</style>
