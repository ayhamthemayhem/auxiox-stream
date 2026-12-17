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
