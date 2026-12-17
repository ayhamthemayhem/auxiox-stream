import { describe, expect, it } from 'vitest';
import { groupLabel, hitHref, hitWhy, inOrder, topHit } from './search';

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

	it('say why they matched when the name does not', () => {
		expect(hitWhy('release_group', hit('g'))).toBeNull();
		expect(hitWhy('release_group', hit('g', { matched: 'spelling' }))).toBe('Close spelling');
		expect(hitWhy('artist', hit('a', { matched: 'other_text' }))).toBe('Under another name');
		expect(hitWhy('playlist', hit('p', { matched: 'other_text' }))).toBe('In the description');
	});
});

describe('search page order', () => {
	const hit = (id: string, score: number) => ({ id, name: id, score });
	const groups = [
		{ type: 'track', hits: [hit('Tidewater', 9)] },
		{ type: 'release_group', hits: [hit('Hollow Coast', 5)] },
		{ type: 'artist', hits: [hit('The Lanterns', 4)] }
	];

	it('keeps one group order whatever scored best', () => {
		expect(inOrder(groups).map((g) => g.type)).toEqual(['artist', 'release_group', 'track']);
	});

	it('puts the best hit on top when the order would bury it', () => {
		expect(topHit(groups)).toEqual({ type: 'track', hit: groups[0].hits[0] });
		const artistFirst = [{ type: 'artist', hits: [hit('Mae Lund', 9)] }, ...groups.slice(1)];
		expect(topHit(artistFirst)).toBeNull();
	});
});
