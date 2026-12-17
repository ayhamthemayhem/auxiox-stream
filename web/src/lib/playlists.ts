// Playing a playlist from where it is listed (cards, search hits, the sidebar).
import { api, call, type Schemas } from './api/client';

type Entry = Schemas['PlaylistEntry'];

/** The entries that can play, as queue tracks, with their entry indexes. */
export function entryTracks(items: readonly Entry[]): Schemas['PlayableTrack'][] {
	return items.flatMap((e) => (e.track && !e.missing ? [e.track] : []));
}

/** Everything needed to play a playlist from the top. */
export async function playlistQueue(id: string) {
	const p = await call(api.GET('/api/v1/playlists/{id}', { params: { path: { id } } }));
	return { tracks: entryTracks(p.items), label: p.name, href: `/playlists/${p.id}`, playlist: p };
}

/** "12 tracks · 47 min", with how many are missing when some are. */
export function playlistSpec(
	p: Pick<Schemas['PlaylistSummary'], 'track_count' | 'missing_count' | 'duration_ms'>,
	count: (n: number, one: string) => string,
	longDuration: (ms: number) => string
): string {
	if (!p.track_count) return 'Empty';
	const parts = [count(p.track_count, 'track')];
	if (p.duration_ms > 0) parts.push(longDuration(p.duration_ms));
	if (p.missing_count) parts.push(`${p.missing_count} not in the library`);
	return parts.join(' · ');
}
