<script lang="ts">
	// Playlists: the listener's own, then the ones others share with everyone on the server.
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { onMount } from 'svelte';
	import NewPlaylist from '#lib/components/NewPlaylist.svelte';
	import PlaylistCard from '#lib/components/PlaylistCard.svelte';
	import { count } from '#lib/format.js';
	import { playlists } from '#lib/stores/playlists.svelte.js';

	let making = $state(false);

	onMount(() => void playlists.load());
</script>

<PageTitle value="Playlists" />

<div class="page">
	<div class="page-head">
		<div>
			<h1>Playlists</h1>
			<p class="spec tabular">
				{#if playlists.loaded}
					{count(playlists.mine.length, 'playlist')}{playlists.shared.length
						? ` · ${playlists.shared.length} shared with you`
						: ''}
				{/if}
			</p>
		</div>
		<button class="btn primary" onclick={() => (making = true)}>New playlist</button>
	</div>

	{#if playlists.error && !playlists.loaded}
		<p class="error">
			Couldn't load the playlists: {playlists.error}.
			<button class="btn ghost" onclick={() => playlists.load()}>Try again</button>
		</p>
	{:else if playlists.loaded && !playlists.list.length}
		<div class="empty">
			<h2>No playlists yet</h2>
			<p class="muted">
				Make one here, or pick <strong>Add to playlist</strong> from a track’s
				<span class="dots" aria-label="more">⋯</span> menu, an album, or the player.
			</p>
		</div>
	{/if}

	{#if playlists.mine.length}
		<section aria-labelledby="mine">
			<h2 id="mine" class="sr-only">Yours</h2>
			<div class="grid">
				{#each playlists.mine as p (p.id)}<PlaylistCard playlist={p} />{/each}
			</div>
		</section>
	{/if}

	{#if playlists.shared.length}
		<section class="section" aria-labelledby="shared">
			<h2 id="shared">Shared with you</h2>
			<div class="grid">
				{#each playlists.shared as p (p.id)}<PlaylistCard playlist={p} />{/each}
			</div>
		</section>
	{/if}
</div>

<NewPlaylist bind:open={making} />

<style>
	.empty {
		max-width: 34rem;
		padding: 2rem 0;
	}
	.empty h2 {
		margin-bottom: 0.5rem;
	}
	.dots {
		font-weight: 700;
	}
</style>
