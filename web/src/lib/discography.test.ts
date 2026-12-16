import { describe, expect, it } from 'vitest';
import { discographyGroup, groupDiscography } from './discography';

describe('discography', () => {
	it('puts secondary types before the primary type', () => {
		expect(discographyGroup('album', [])).toBe('Albums');
		expect(discographyGroup('ep', [])).toBe('EPs');
		expect(discographyGroup('Single', [])).toBe('Singles');
		expect(discographyGroup('album', ['compilation'])).toBe('Compilations');
		expect(discographyGroup('album', ['compilation', 'dj-mix'])).toBe('DJ mixes');
		expect(discographyGroup('album', ['soundtrack'])).toBe('Soundtracks');
		expect(discographyGroup('album', ['Live'])).toBe('Live');
		expect(discographyGroup('broadcast', [])).toBe('Other');
		expect(discographyGroup(null, [])).toBe('Albums');
	});

	it('groups in display order', () => {
		const items = [
			{ id: 1, primary_type: 'ep', secondary_types: [] },
			{ id: 2, primary_type: 'album', secondary_types: [] },
			{ id: 3, primary_type: 'album', secondary_types: ['live'] },
			{ id: 4, primary_type: 'album', secondary_types: [] }
		];
		expect(groupDiscography(items).map((g) => [g.group, g.items.map((i) => i.id)])).toEqual([
			['Albums', [2, 4]],
			['EPs', [1]],
			['Live', [3]]
		]);
	});
});
