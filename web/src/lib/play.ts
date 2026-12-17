// Playing things straight from where they are listed (search results, cards), without
// opening their page first.
import { api, call, type Schemas } from './api/client';
import { albumQueue } from './albums';
import { playlistQueue } from './playlists';
import { player } from './stores/player.svelte';
import { toast } from './stores/toast.svelte';

/** Search hit types that can play from the result list. */
const PLAYABLE = new Set(['track', 'release_group', 'artist', 'playlist']);

export function canPlayHit(type: string, hit: Schemas['SearchHit']): boolean {
	return PLAYABLE.has(type) && (type !== 'track' || !!hit.album_id);
}

/** A row of the track list as the player takes it. */
export function listedTrack(t: Schemas['TrackItem']): Schemas['PlayableTrack'] {
	return {
		track_id: t.id,
		release_id: t.release_id,
		album_id: t.album_id,
		release_title: t.release_title,
		cover_image_id: t.cover_image_id,
		title: t.title,
		artist_credit: t.artist_credit,
		artist_id: t.artist_id,
		disc: t.disc,
		position: t.position,
		length_ms: t.length_ms,
		file_id: t.file.id,
		file: t.file
	};
}

/** An artist's albums in the library, oldest first, each on its preferred edition. */
export async function artistQueue(id: string, name: string) {
	const tracks = await call(
		api.GET('/api/v1/library/artists/{id}/tracks', { params: { path: { id } } })
	);
	return { tracks, label: name, href: `/artists/${id}` };
}

/** Plays an album, an artist or a playlist from the top, or a track within its album (its
 *  edition, from it on). */
export async function playHit(type: string, hit: Schemas['SearchHit']): Promise<void> {
	try {
		if (type === 'release_group') {
			const q = await albumQueue(hit.id);
			player.play(q.tracks, 0, { label: q.label, href: q.href });
		} else if (type === 'artist') {
			const q = await artistQueue(hit.id, hit.name);
			player.play(q.tracks, 0, { label: q.label, href: q.href });
		} else if (type === 'playlist') {
			const q = await playlistQueue(hit.id);
			player.play(q.tracks, 0, { label: q.label, href: q.href });
		} else if (type === 'track' && hit.album_id) {
			const q = await albumQueue(hit.album_id, hit.release_id);
			const at = q.tracks.findIndex((t) => t.track_id === hit.id);
			player.play(q.tracks, Math.max(0, at), { label: q.label, href: q.href });
		}
	} catch (e) {
		toast.show(`Couldn't play ${hit.name}: ${(e as Error).message ?? e}`);
	}
}

/**
 * The tracks of a label's or a studio's releases that are in the library, release by
 * release in the order listed, for its "Play all".
 */
export async function releasesQueue(
	releases: readonly Schemas['EntityRelease'][]
): Promise<Schemas['PlayableTrack'][]> {
	const own = releases.filter((r) => r.in_library && r.album_id);
	const queues = await Promise.all(own.map((r) => albumQueue(r.album_id, r.release_id)));
	return queues.flatMap((q) => q.tracks);
}
