<script lang="ts">
	// Studio page (PER-005): releases recorded, mixed or mastered there.
	import Missing from '#lib/components/Missing.svelte';
	import PageLoading from '#lib/components/PageLoading.svelte';
	import { loadError, type LoadError } from '#lib/load-error.js';
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { page } from '$app/state';
	import { api, call, type Schemas } from '#lib/api/client.js';
	import About from '#lib/components/About.svelte';
	import BackLink from '#lib/components/BackLink.svelte';
	import ReleasesPlay from '#lib/components/ReleasesPlay.svelte';
	import ExternalLinks from '#lib/components/ExternalLinks.svelte';
	import ReleaseList from '#lib/components/ReleaseList.svelte';
	import { count, lifeSpan } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';

	let place = $state<Schemas['PlaceDetail'] | null>(null);
	let error = $state<LoadError | null>(null);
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
			error = loadError(e);
		}
	}

	const facts = $derived(
		place
			? [place.type ?? 'Studio', place.area, lifeSpan(place.begin_date, place.end_date)].filter(
					Boolean
				)
			: []
	);

	/** "lat,lon" from MusicBrainz as a map link, never as bare numbers. */
	const map = $derived.by(() => {
		const [lat, lon] = (place?.coordinates ?? '').split(',').map(Number);
		if (!Number.isFinite(lat) || !Number.isFinite(lon)) return null;
		return `https://www.openstreetmap.org/?mlat=${lat}&mlon=${lon}#map=15/${lat}/${lon}`;
	});
</script>

<PageTitle value={place?.name} />

<div class="page">
	<BackLink href="/albums" label="Albums" back />
	{#if error}
		<Missing
			{error}
			what="studio"
			list={{ href: '/albums', label: 'Albums' }}
			onretry={() => void load(id)}
		/>
	{:else if place}
		<header>
			<h1>{place.name}</h1>
			{#if place.disambiguation}<p class="muted">{place.disambiguation}</p>{/if}
			<p class="spec">{facts.join(' · ')}</p>
			{#if place.address || map}
				<p class="small muted where">
					{#if place.address}<span>{place.address}</span>{/if}
					{#if map}<a class="link" href={map} target="_blank" rel="noopener noreferrer">
							Show on map
						</a>{/if}
				</p>
			{/if}
			<ReleasesPlay
				releases={place.releases}
				context={{ label: place.name, href: `/places/${place.id}` }}
			/>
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
		<PageLoading label="Loading the studio" sleeve={false} />
	{/if}
</div>

<style>
	header p {
		margin: 0.4rem 0 0;
	}
	.where span + a::before {
		content: '·';
		margin: 0 0.3em;
		color: var(--fg-muted);
		display: inline-block;
	}
</style>
