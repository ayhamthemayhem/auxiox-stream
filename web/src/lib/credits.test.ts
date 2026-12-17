import { describe, expect, it } from 'vitest';
import type { Schemas } from './api/client';
import {
	creditDetails,
	dateRange,
	fullTrackCredits,
	groupByPerson,
	groupByRole,
	linerNote,
	roleName,
	trackCredits,
	trackRange
} from './credits';

type Credit = Schemas['CreditEntry'];

function credit(p: Partial<Credit> & Pick<Credit, 'id' | 'name' | 'role' | 'category'>): Credit {
	return {
		attributes: [],
		category_label: p.category,
		hidden: false,
		role_label: p.role,
		sources: ['musicbrainz'],
		track_ids: [],
		track_numbers: [],
		...p
	};
}

const bass = credit({
	id: 'c1',
	name: 'Mae Lund',
	artist_id: 'mae',
	role: 'performer',
	role_label: 'Performer',
	instrument: 'bass guitar',
	category: 'performance',
	category_label: 'Performance',
	track_ids: ['t1', 't3', 't2'],
	track_numbers: ['1', '3', '2'],
	sources: ['discogs', 'musicbrainz']
});
const composer = credit({
	id: 'c2',
	name: 'Mae Lund',
	artist_id: 'mae',
	role: 'composer',
	role_label: 'Composer',
	category: 'writing',
	category_label: 'Writing',
	track_ids: ['t5'],
	track_numbers: ['5']
});
const guitar = credit({
	id: 'c3',
	name: 'Rhys Calder',
	artist_id: 'rhys',
	role: 'performer',
	role_label: 'Performer',
	instrument: 'guitar',
	category: 'performance',
	category_label: 'Performance'
});
const studio = credit({
	id: 'c4',
	name: 'Saltmarsh Studio',
	place_id: 'salt',
	role: 'recorded_at',
	role_label: 'Recorded at',
	category: 'studios',
	category_label: 'Studios',
	date_begin: '2010-09',
	date_end: '2010-10'
});

describe('trackRange', () => {
	it('compresses runs of three or more', () => {
		expect(trackRange(['1', '3', '2'])).toBe('tracks 1–3');
		expect(trackRange(['1', '2', '3', '5'])).toBe('tracks 1–3, 5');
		expect(trackRange(['2', '5', '9'])).toBe('tracks 2, 5, 9');
		expect(trackRange(['1', '2'])).toBe('tracks 1, 2');
	});

	it('says "track" for one', () => {
		expect(trackRange(['5'])).toBe('track 5');
		expect(trackRange(['5', '5'])).toBe('track 5');
	});

	it('handles vinyl sides and disc numbers', () => {
		expect(trackRange(['A1', 'A2', 'A3', 'B2'])).toBe('tracks A1–A3, B2');
		expect(trackRange(['B1', 'A2', 'A1'])).toBe('tracks A1, A2, B1');
		expect(trackRange(['1-1', '1-2', '1-3', '2-1'])).toBe('tracks 1-1 to 1-3, 2-1');
		expect(trackRange(['1-9', '1-10', '1-11'])).toBe('tracks 1-9 to 1-11');
	});

	it('keeps numbers it cannot parse', () => {
		expect(trackRange(['1', 'bonus'])).toBe('tracks 1, bonus');
		expect(trackRange([])).toBe('');
	});
});

describe('credit lines', () => {
	it('names performers by instrument', () => {
		expect(roleName(bass)).toBe('Bass guitar');
		expect(roleName(composer)).toBe('Composer');
	});

	it('lists the details after a name', () => {
		expect(creditDetails(bass)).toEqual(['tracks 1–3']);
		expect(creditDetails(studio)).toEqual(['Sep 2010 – Oct 2010']);
		expect(
			creditDetails({
				...composer,
				credited_as: 'M. Lund',
				attributes: ['guest'],
				track_numbers: []
			})
		).toEqual(['as M. Lund', 'guest']);
	});

	it('formats studio dates', () => {
		expect(dateRange('2010-09', '2010-10')).toBe('Sep 2010 – Oct 2010');
		expect(dateRange('2010', '2010')).toBe('2010');
		expect(dateRange('1999', null)).toBe('from 1999');
		expect(dateRange(null, null)).toBe('');
	});
});

describe('grouping', () => {
	const all = [bass, studio, guitar, composer];

	it('groups by category in §6.3 order, then by role and instrument', () => {
		const groups = groupByRole(all);
		expect(groups.map((g) => g.category)).toEqual(['writing', 'performance', 'studios']);
		expect(groups[1].roles.map((r) => r.name)).toEqual(['Bass guitar', 'Guitar']);
		expect(groups[1].roles[0].credits).toEqual([bass]);
	});

	it('groups by person with all their roles', () => {
		const people = groupByPerson(all);
		expect(people.map((p) => p.name)).toEqual(['Mae Lund', 'Rhys Calder', 'Saltmarsh Studio']);
		expect(people[0].credits.map((c) => c.role)).toEqual(['composer', 'performer']);
		expect(people[0].href).toBe('/artists/mae');
		expect(people[2].href).toBe('/places/salt');
	});

	it('finds the credits of one track', () => {
		expect(trackCredits(all, 't2')).toEqual([bass]);
		expect(trackCredits(all, 't5')).toEqual([composer]);
		expect(trackCredits(all, 't8')).toEqual([]);
	});

	it('adds the release-wide credits that cover every track, but not studios', () => {
		expect(fullTrackCredits(all, 't2')).toEqual([bass, guitar]);
		expect(fullTrackCredits(all, 't8')).toEqual([guitar]);
		const unresolved = { ...guitar, id: 'c9', unresolved_tracks: 'C1 to C3' };
		expect(fullTrackCredits([unresolved], 't8')).toEqual([]);
	});
});

describe('linerNote', () => {
	const credits: Credit[] = [
		credit({
			id: 'a',
			name: 'The Lanterns',
			artist_id: 'l',
			role: 'main',
			category: 'main_artists'
		}),
		credit({
			id: 'w1',
			name: 'Rhys Calder',
			artist_id: 'rhys',
			role: 'composer',
			role_label: 'Composer',
			category: 'writing',
			category_label: 'Writing'
		}),
		credit({
			id: 'w2',
			name: 'Rhys Calder',
			artist_id: 'rhys',
			role: 'lyricist',
			role_label: 'Lyricist',
			category: 'writing',
			category_label: 'Writing'
		}),
		credit({
			id: 'p1',
			name: 'Rhys Calder',
			artist_id: 'rhys',
			role: 'vocals',
			role_label: 'Vocals',
			attributes: ['lead'],
			category: 'performance',
			category_label: 'Performance'
		}),
		credit({
			id: 'p2',
			name: 'Mae Lund',
			artist_id: 'mae',
			role: 'performer',
			role_label: 'Performer',
			instrument: 'bass guitar',
			category: 'performance',
			category_label: 'Performance',
			track_ids: ['t5'],
			track_numbers: ['5']
		}),
		credit({
			id: 'h',
			name: 'Hidden Person',
			artist_id: 'h',
			role: 'producer',
			role_label: 'Producer',
			category: 'production',
			hidden: true
		}),
		credit({
			id: 's1',
			name: 'Harbour Studio',
			place_id: 'harbour',
			role: 'recorded_at',
			role_label: 'Recorded at',
			category: 'studios',
			date_begin: '2010-09',
			date_end: '2010-10'
		}),
		credit({
			id: 'x',
			name: 'Cover Artist',
			artist_id: 'c',
			role: 'design',
			role_label: 'Design',
			category: 'artwork'
		})
	];
	const release = {
		credits,
		labels: [{ id: 'dw', name: 'Driftwood Records', catalog_number: 'DW-041' }],
		date: '2011-03-14'
	};

	it('groups each person once per line with all their roles', () => {
		const rows = linerNote(release, 't1');
		expect(rows.map((r) => r.label)).toEqual([
			'Written by',
			'Performed by',
			'Recorded at',
			'Label'
		]);
		expect(rows[0].entries).toEqual([
			{ key: 'rhys', name: 'Rhys Calder', href: '/artists/rhys', detail: 'Composer, Lyricist' }
		]);
		expect(rows[1].entries.map((e) => e.detail)).toEqual(['Vocals (lead)']);
		expect(rows[2].entries[0]).toMatchObject({ href: '/places/harbour' });
		expect(rows[3].entries[0]).toMatchObject({
			name: 'Driftwood Records',
			href: '/labels/dw',
			detail: 'DW-041 · 2011'
		});
	});

	it('adds credits for this track only, and leaves hidden ones and artwork out', () => {
		const rows = linerNote(release, 't5');
		const performed = rows.find((r) => r.label === 'Performed by')!;
		expect(performed.entries.map((e) => `${e.name}: ${e.detail}`)).toEqual([
			'Mae Lund: Bass guitar',
			'Rhys Calder: Vocals (lead)'
		]);
		expect(rows.some((r) => r.entries.some((e) => e.name === 'Hidden Person'))).toBe(false);
		expect(rows.some((r) => r.entries.some((e) => e.name === 'Cover Artist'))).toBe(false);
	});

	it('is empty without credits or labels', () => {
		expect(linerNote({ credits: [], labels: [], date: null }, 't1')).toEqual([]);
	});
});
