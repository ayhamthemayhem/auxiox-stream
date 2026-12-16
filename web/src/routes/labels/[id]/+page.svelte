<script lang="ts">
	// Label page (PER-005): releases on the label with their catalogue numbers.
	import { page } from '$app/state';
	import { ApiError, api, call, type Schemas } from '#lib/api/client.js';
	import About from '#lib/components/About.svelte';
	import ExternalLinks from '#lib/components/ExternalLinks.svelte';
	import ReleaseList from '#lib/components/ReleaseList.svelte';
	import { count } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';

	let label = $state<Schemas['LabelDetail'] | null>(null);
	let error = $state<string | null>(null);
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
			error = e instanceof ApiError && e.status === 404 ? 'This label is not known.' : String(e);
		}
	}

	const facts = $derived(
		label
			? [
					label.type,
					label.country,
					label.label_code ? `LC ${String(label.label_code).padStart(5, '0')}` : null
				].filter(Boolean)
			: []
	);
</script>

<svelte:head>
	{#if label}<title>{label.name} · Auxiox</title>{/if}
</svelte:head>

<div class="page">
	{#if error}
		<p class="muted">{error}</p>
	{:else if label}
		<header>
			<div class="kind small">Label</div>
			<h1>{label.name}</h1>
			{#if label.disambiguation}<p class="muted">{label.disambiguation}</p>{/if}
			{#if facts.length}<p class="muted">{facts.join(' · ')}</p>{/if}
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
