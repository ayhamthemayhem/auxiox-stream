import { describe, expect, it } from 'vitest';
import { groupLabel, hitHref } from './search';

const hit = (id: string, extra: object = {}) => ({ id, name: 'x', score: 1, ...extra });

describe('search hits', () => {
	it('link to their pages', () => {
		expect(hitHref('artist', hit('a1'))).toBe('/artists/a1');
		expect(hitHref('person', hit('p1'))).toBe('/artists/p1');
		expect(hitHref('release_group', hit('rg'))).toBe('/albums/rg');
		expect(hitHref('work', hit('w'))).toBe('/works/w');
		expect(hitHref('playlist', hit('pl'))).toBe('/playlists/pl');
		expect(hitHref('label', hit('l'))).toBe('/labels/l');
		expect(hitHref('place', hit('s'))).toBe('/places/s');
	});

	it('open a track on its album and edition', () => {
		expect(hitHref('track', hit('t1', { album_id: 'rg', release_id: 'r1' }))).toBe(
			'/albums/rg?edition=r1#track-t1'
		);
		expect(hitHref('track', hit('t1'))).toBe('/tracks');
	});

	it('have group headings', () => {
		expect(groupLabel('release_group')).toBe('Albums');
		expect(groupLabel('place')).toBe('Studios');
	});
});
