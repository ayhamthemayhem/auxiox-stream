<script lang="ts">
	// Label page (PER-005): releases on the label with their catalogue numbers.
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
	import { count, countryName, labelKind } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';

	let label = $state<Schemas['LabelDetail'] | null>(null);
	let error = $state<LoadError | null>(null);
	const id = $derived(page.params.id ?? '');

	$effect(() => {
		void live.libraryVersion;
		void load(id);
	});

	async function load(labelId: string) {
		error = null;
		try {
			label = await call(
				api.GET('/api/v1/library/labels/{id}', { params: { path: { id: labelId } } })
			);
		} catch (e) {
			label = null;
			error = loadError(e);
		}
	}

	// "Record label · United Kingdom · label code LC 40411".
	const facts = $derived(
		label
			? [
					labelKind(label.type),
					countryName(label.country),
					label.label_code ? `label code LC ${String(label.label_code).padStart(5, '0')}` : null
				].filter(Boolean)
			: []
	);
</script>

<PageTitle value={label?.name} />

<div class="page">
	<BackLink href="/albums" label="Albums" back />
	{#if error}
		<Missing
			{error}
			what="label"
			list={{ href: '/albums', label: 'Albums' }}
			onretry={() => void load(id)}
		/>
	{:else if label}
		<header>
			<h1>{label.name}</h1>
			{#if label.disambiguation}<p class="muted">{label.disambiguation}</p>{/if}
			<p class="spec">{facts.join(' · ')}</p>
			<ReleasesPlay
				releases={label.releases}
				context={{ label: label.name, href: `/labels/${label.id}` }}
			/>
		</header>
		{#if label.descriptions.length}
			<section class="section"><About descriptions={label.descriptions} /></section>
		{/if}
		<section class="section" aria-labelledby="h-releases">
			<h2 id="h-releases">
				Releases <span class="muted small">{count(label.releases.length, 'release')}</span>
			</h2>
			<ReleaseList releases={label.releases} />
		</section>
		{#if label.links.length}
			<section class="section" aria-labelledby="h-links">
				<h2 id="h-links">Links</h2>
				<ExternalLinks links={label.links} />
			</section>
		{/if}
	{:else}
		<PageLoading label="Loading the label" sleeve={false} />
	{/if}
</div>

<style>
	header p {
		margin: 0.4rem 0 0;
	}
</style>
