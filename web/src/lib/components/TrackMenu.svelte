<script lang="ts">
	// A track's (or a set of tracks') "⋯" menu: Play next, Add to queue, Add to playlist,
	// and the way to its album. Pages add their own items (credits, remove from playlist).
	import type { Schemas } from '#lib/api/client.js';
	import { canPlayTrack } from '#lib/playable.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { picker } from '#lib/stores/playlists.svelte.js';
	import type { MenuItem } from '#lib/menu.js';
	import Menu from './Menu.svelte';

	let {
		tracks,
		label,
		album = true,
		extra = [],
		name
	}: {
		tracks: Schemas['PlayableTrack'][];
		/** What the tracks are: a title, "Hollow Coast". */
		label: string;
		/** Offer "Go to album" (not on the album's own page). */
		album?: boolean;
		extra?: (MenuItem | null)[];
		/** The button's name when "More for {label}" could be mistaken for a row's: a hero's
		 *  "More for the album Hollow Coast" beside its track "Hollow Coast". */
		name?: string;
	} = $props();

	const playable = $derived(tracks.some((t) => canPlayTrack(t)));
	const one = $derived(tracks.length === 1 ? tracks[0] : null);

	const items = $derived<(MenuItem | null)[]>([
		{
			label: 'Play next',
			icon: 'playNext',
			run: () => player.playNext(tracks),
			disabled: !playable
		},
		{
			label: 'Add to queue',
			icon: 'queue',
			run: () => player.addToQueue(tracks),
			disabled: !playable
		},
		{
			label: 'Add to playlist…',
			icon: 'playlistAdd',
			run: () => picker.open(tracks, label),
			disabled: !tracks.some((t) => t.file_id)
		},
		...(album && one?.album_id
			? [
					null,
					{
						label: 'Go to album',
						icon: 'album' as const,
						href: `/albums/${one.album_id}?edition=${one.release_id}#track-${one.track_id}`
					}
				]
			: []),
		...(extra.length ? [null, ...extra] : [])
	]);
</script>

<Menu {items} label={name ?? `More for ${label}`} title={label} />
