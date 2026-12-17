// An album as the player takes it: the tracks of one edition, in order, with their files.
// Shared by the album page and every "play this album" button (covers, search results).
import { api, call, type Schemas } from './api/client';
import { creditText } from './format';

type Track = Schemas['PlayableTrack'];

/** The edition's tracks as playable entries (tracks without a file have no `file_id`). */
export function releaseQueue(
	release: Schemas['ReleaseDetail'],
	album?: Pick<Schemas['AlbumDetail'], 'cover_image_id' | 'artist_credit'> | null
): Track[] {
	const albumCredit = creditText(album?.artist_credit);
	return release.media.flatMap((m) =>
		m.tracks.map((t) => ({
			track_id: t.id,
			release_id: release.id,
			album_id: release.album.id,
			release_title: release.title,
			cover_image_id: release.cover_image_id ?? album?.cover_image_id,
			title: t.title,
			artist_credit: creditText(t.artist_credit) || albumCredit,
			artist_id: t.artist_credit[0]?.artist_id ?? album?.artist_credit[0]?.artist_id ?? null,
			disc: m.position,
			position: t.position,
			length_ms: t.length_ms,
			file_id: t.files[0]?.id ?? null,
			file: t.files[0] ?? null
		}))
	);
}

/**
 * Loads one edition of an album for playing it without opening the page: the given one, or
 * the album's preferred edition (ED-003).
 */
export async function albumQueue(
	albumId: string,
	editionId?: string | null
): Promise<{ tracks: Track[]; label: string; href: string }> {
	const album = await call(
		api.GET('/api/v1/library/release-groups/{id}', { params: { path: { id: albumId } } })
	);
	const id = editionId ?? album.preferred_edition_id ?? album.editions[0]?.id;
	if (!id) return { tracks: [], label: album.title, href: `/albums/${albumId}` };
	const release = await call(
		api.GET('/api/v1/library/releases/{id}', { params: { path: { id } } })
	);
	return {
		tracks: releaseQueue(release, album),
		label: release.title,
		href: `/albums/${albumId}?edition=${release.id}`
	};
}
