import { describe, expect, it } from 'vitest';
import type { Schemas } from './api/client';
import {
	assignTrack,
	candidateFacts,
	diffLevel,
	diffSeconds,
	initialAssignments,
	sameAssignments,
	titleDiff,
	toFileAssignments,
	unassignedTracks
} from './review';

describe('duration differences', () => {
	it('formats with a sign', () => {
		expect(diffSeconds(2000)).toBe('+2.0 s');
		expect(diffSeconds(-1540)).toBe('−1.5 s');
		expect(diffSeconds(0)).toBe('0 s');
		expect(diffSeconds(40)).toBe('0 s');
		expect(diffSeconds(null)).toBe('');
	});

	it('rates them like the matcher', () => {
		expect(diffLevel(-3000)).toBe('good');
		expect(diffLevel(7000)).toBe('weak');
		expect(diffLevel(12000)).toBe('bad');
		expect(diffLevel(undefined)).toBe('none');
	});
});

describe('titleDiff', () => {
	it('marks nothing for equal titles', () => {
		expect(titleDiff('Tidewater', 'Tidewater')).toEqual([{ text: 'Tidewater', same: true }]);
		expect(titleDiff('salt in the lamps', 'Salt in the Lamps!')).toEqual([
			{ text: 'Salt in the Lamps!', same: true }
		]);
	});

	it('marks the words that differ', () => {
		expect(titleDiff('Salt in the Lamp', 'Salt in the Lamps')).toEqual([
			{ text: 'Salt in the ', same: true },
			{ text: 'Lamps', same: false }
		]);
		expect(titleDiff('Parallax', 'Parallax (2018 Remaster)')).toEqual([
			{ text: 'Parallax ', same: true },
			{ text: '(2018 Remaster)', same: false }
		]);
	});

	it('ignores accents', () => {
		expect(titleDiff('Cafe', 'Café')).toEqual([{ text: 'Café', same: true }]);
	});
});

describe('assignments', () => {
	const alignment = [
		{ file: 0, track: 0, title_similarity: 1 },
		{ file: 1, track: 1, title_similarity: 1 },
		{ file: 2, track: 3, title_similarity: 0.5 }
	];

	it('starts from the matcher alignment', () => {
		expect(initialAssignments(4, alignment)).toEqual([0, 1, 3, null]);
	});

	it('swaps when a track is taken', () => {
		const a = initialAssignments(4, alignment);
		expect(assignTrack(a, 0, 1)).toEqual([1, 0, 3, null]);
		expect(assignTrack(a, 3, 0)).toEqual([null, 1, 3, 0]);
		expect(assignTrack(a, 2, null)).toEqual([0, 1, null, null]);
		expect(assignTrack(a, 2, 2)).toEqual([0, 1, 2, null]);
	});

	it('lists tracks without a file', () => {
		expect(unassignedTracks([0, 1, 3, null], 5)).toEqual([2, 4]);
	});

	it('compares and converts', () => {
		expect(sameAssignments([0, 1], [0, 1])).toBe(true);
		expect(sameAssignments([0, 1], [1, 0])).toBe(false);
		const files = ['a', 'b'].map((id) => ({
			id,
			file_name: id,
			duration_ms: 1,
			quality: 'Lossless'
		}));
		expect(toFileAssignments(files, [1, null])).toEqual([
			{ file_id: 'a', track: 1 },
			{ file_id: 'b', track: null }
		]);
	});
});

describe('candidate facts', () => {
	const cand = (over: Partial<Schemas['Candidate']>) =>
		({
			date: '2011-05-02',
			country: 'GB',
			labels: ['Driftwood'],
			formats: ['CD'],
			track_count: 8,
			barcode: null,
			status: 'official',
			...over
		}) as Schemas['Candidate'];

	it('marks only the fields the candidates disagree on', () => {
		const a = cand({});
		const b = cand({ formats: ['Vinyl'], country: 'GB' });
		const facts = candidateFacts(b, [a, b]);
		expect(facts.filter((f) => f.differs).map((f) => f.text)).toEqual(['Vinyl']);
		expect(facts.map((f) => f.text)).toEqual([
			'2 May 2011',
			'GB',
			'Driftwood',
			'Vinyl',
			'8 tracks',
			'official'
		]);
	});

	it('marks nothing for a single candidate', () => {
		expect(candidateFacts(cand({}), [cand({})]).some((f) => f.differs)).toBe(false);
	});
});
