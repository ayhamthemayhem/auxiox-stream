<script lang="ts">
	import { page } from '$app/state';
	import { ApiError, api, call, type Schemas } from '#lib/api/client.js';
	import AlbumCard from '#lib/components/AlbumCard.svelte';
	import Cover from '#lib/components/Cover.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import { count } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';

	let artist = $state<Schemas['ArtistDetail'] | null>(null);
	let error = $state<string | null>(null);
	const id = $derived(page.params.id ?? '');

	$effect(() => {
		void live.libraryVersion;
		void load(id);
	});

	async function load(artistId: string) {
		error = null;
		try {
			artist = await call(
				api.GET('/api/v1/library/artists/{id}', { params: { path: { id: artistId } } })
			);
		} catch (e) {
			artist = null;
			error =
				e instanceof ApiError && e.status === 404
					? 'This artist is no longer in the library.'
					: String(e);
		}
	}

	const life = $derived.by(() => {
		if (!artist) return '';
		const parts = [artist.type, artist.country];
		if (artist.begin_date)
			parts.push(`${artist.begin_date.slice(0, 4)}–${artist.end_date?.slice(0, 4) ?? ''}`);
		return parts.filter(Boolean).join(' · ');
	});
</script>

<div class="page">
	<a class="back small muted" href="/artists"><Icon name="back" size={16} /> Artists</a>
	{#if error}
		<p class="muted">{error}</p>
	{:else if artist}
		<header class="head">
			<div class="pic"><Cover title={artist.name} size={256} round /></div>
			<div>
				<div class="kind small">Artist</div>
				<h1>{artist.name}</h1>
				<p class="muted">
					{count(artist.album_count, 'album')} · {count(artist.track_count, 'track')}
					{#if life}· {life}{/if}
					{#if artist.disambiguation}· {artist.disambiguation}{/if}
				</p>
			</div>
		</header>

		{#if artist.albums.length}
			<section class="section">
				<h2>Albums</h2>
				<div class="grid">
					{#each artist.albums as album (album.id)}<AlbumCard {album} />{/each}
				</div>
			</section>
		{/if}
		{#if artist.appears_on.length}
			<section class="section">
				<h2>Appears on</h2>
				<div class="grid">
					{#each artist.appears_on as album (album.id)}<AlbumCard {album} />{/each}
				</div>
			</section>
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
		display: flex;
		align-items: center;
		gap: 1.75rem;
	}
	.pic {
		width: 150px;
		flex-shrink: 0;
	}
	.kind {
		text-transform: uppercase;
		letter-spacing: 0.08em;
		font-weight: 700;
		color: var(--accent);
		margin-bottom: 0.3rem;
	}
	h1 {
		font-size: clamp(1.6rem, 3.5vw, 2.8rem);
	}
	p {
		margin: 0.5rem 0 0;
	}
	@media (max-width: 760px) {
		.pic {
			width: 96px;
		}
		.head {
			gap: 1rem;
		}
	}
</style>
