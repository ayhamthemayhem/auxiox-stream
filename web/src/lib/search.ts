// Search results (§6.10): where each kind of hit leads, and the group headings.
import type { Schemas } from './api/client';

const GROUP_LABELS: Record<string, string> = {
	artist: 'Artists',
	person: 'People',
	release_group: 'Albums',
	track: 'Tracks',
	work: 'Works',
	label: 'Labels',
	place: 'Studios',
	playlist: 'Playlists'
};

export function groupLabel(type: string): string {
	return GROUP_LABELS[type] ?? type;
}

const KIND: Record<string, string> = {
	release_group: 'Album',
	track: 'Track',
	work: 'Work',
	label: 'Label',
	place: 'Studio',
	playlist: 'Playlist'
};

/** What a single hit is, for the top result. Artists and people say it in their subtitle. */
/** Why a hit is there when its name doesn't show it: "Close spelling", "Under another name". */
export function hitWhy(type: string, hit: Schemas['SearchHit']): string | null {
	if (hit.matched === 'spelling') return 'Close spelling';
	if (hit.matched === 'other_text')
		return type === 'playlist' ? 'In the description' : 'Under another name';
	return null;
}

export function hitKind(type: string): string | null {
	return KIND[type] ?? null;
}

/** One order for the results page, whatever the query, so each group stays where it was. */
const ORDER = ['artist', 'release_group', 'track', 'playlist', 'person', 'work', 'label', 'place'];

function rank(type: string): number {
	const i = ORDER.indexOf(type);
	return i < 0 ? ORDER.length : i;
}

export function inOrder(groups: Schemas['SearchGroup'][]): Schemas['SearchGroup'][] {
	return [...groups].sort((a, b) => rank(a.type) - rank(b.type));
}

/** The best hit of all, when the fixed order puts it somewhere other than first. */
export function topHit(
	groups: Schemas['SearchGroup'][]
): { type: string; hit: Schemas['SearchHit'] } | null {
	let best: { type: string; hit: Schemas['SearchHit'] } | null = null;
	for (const g of groups)
		for (const hit of g.hits) if (!best || hit.score > best.hit.score) best = { type: g.type, hit };
	const first = inOrder(groups)[0]?.hits[0];
	return best && best.hit !== first ? best : null;
}

/** The page a search hit opens. Tracks open their album at the right edition. */
export function hitHref(type: string, hit: Schemas['SearchHit']): string {
	const id = encodeURIComponent(hit.id);
	switch (type) {
		case 'artist':
		case 'person':
			return `/artists/${id}`;
		case 'release_group':
			return `/albums/${id}`;
		case 'track':
			if (!hit.album_id) return '/tracks';
			return `/albums/${encodeURIComponent(hit.album_id)}${
				hit.release_id ? `?edition=${encodeURIComponent(hit.release_id)}` : ''
			}#track-${id}`;
		case 'work':
			return `/works/${id}`;
		case 'label':
			return `/labels/${id}`;
		case 'place':
			return `/places/${id}`;
		case 'playlist':
			return `/playlists/${id}`;
		default:
			return `/search?q=${encodeURIComponent(hit.name)}`;
	}
}
