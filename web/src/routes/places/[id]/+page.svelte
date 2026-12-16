<script lang="ts">
	// Studio page (PER-005): releases recorded, mixed or mastered there.
	import { page } from '$app/state';
	import { ApiError, api, call, type Schemas } from '#lib/api/client.js';
	import About from '#lib/components/About.svelte';
	import ExternalLinks from '#lib/components/ExternalLinks.svelte';
	import ReleaseList from '#lib/components/ReleaseList.svelte';
	import { count, lifeSpan } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';

	let place = $state<Schemas['PlaceDetail'] | null>(null);
	let error = $state<string | null>(null);
	const id = $derived(page.params.id ?? '');

	$effect(() => {
		void live.libraryVersion;
		void load(id);
	});

	async function load(placeId: string) {
		error = null;
		try {
			place = await call(
				api.GET('/api/v1/library/places/{id}', { params: { path: { id: placeId } } })
			);
		} catch (e) {
			place = null;
			error = e instanceof ApiError && e.status === 404 ? 'This studio is not known.' : String(e);
		}
	}

	const facts = $derived(
		place
			? [place.type, place.area, lifeSpan(place.begin_date, place.end_date)].filter(Boolean)
			: []
	);
</script>

<svelte:head>
	{#if place}<title>{place.name} · Auxiox</title>{/if}
</svelte:head>

<div class="page">
	{#if error}
		<p class="muted">{error}</p>
	{:else if place}
		<header>
			<div class="kind small">{place.type ?? 'Studio'}</div>
			<h1>{place.name}</h1>
			{#if place.disambiguation}<p class="muted">{place.disambiguation}</p>{/if}
			{#if facts.length}<p class="muted">{facts.join(' · ')}</p>{/if}
			{#if place.address}<p class="small muted">{place.address}</p>{/if}
			{#if place.coordinates}<p class="small faint">{place.coordinates}</p>{/if}
		</header>
		{#if place.descriptions.length}
			<section class="section"><About descriptions={place.descriptions} /></section>
		{/if}
		<section class="section" aria-labelledby="h-releases">
			<h2 id="h-releases">
				Releases made here <span class="muted small">
					{count(place.releases.length, 'release')}
				</span>
			</h2>
			<ReleaseList releases={place.releases} />
		</section>
		{#if place.links.length}
			<section class="section" aria-labelledby="h-links">
				<h2 id="h-links">Links</h2>
				<ExternalLinks links={place.links} />
			</section>
		{/if}
	{:else}
		<p class="muted">Loading…</p>
	{/if}
</div>

<style>
	.kind {
		text-transform: uppercase;
		letter-spacing: 0.08em;
		font-weight: 700;
		color: var(--accent);
		margin-bottom: 0.3rem;
	}
	header p {
		margin: 0.4rem 0 0;
	}
</style>
