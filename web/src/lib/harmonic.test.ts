import { describe, expect, it } from 'vitest';
import {
	camelotDistance,
	harmonicOrder,
	mixCost,
	tempoDistance,
	transitionCost,
	type MixPoint
} from './harmonic';

describe('camelotDistance', () => {
	it('counts steps round the wheel', () => {
		expect(camelotDistance('8A', '8A')).toBe(0);
		expect(camelotDistance('8A', '9A')).toBe(1);
		expect(camelotDistance('8A', '7A')).toBe(1);
		expect(camelotDistance('8A', '8B')).toBe(1);
		expect(camelotDistance('8A', '9B')).toBe(2);
		expect(camelotDistance('12A', '1A')).toBe(1);
		expect(camelotDistance('1B', '7B')).toBe(6);
		expect(camelotDistance('08a', '8A')).toBe(0);
	});
	it('does not guess for codes it cannot read', () => {
		expect(camelotDistance('H', '8A')).toBeNaN();
		expect(camelotDistance('13A', '8A')).toBeNaN();
	});
});

describe('tempoDistance', () => {
	it('is a percentage of the slower tempo', () => {
		expect(tempoDistance(120, 126)).toBeCloseTo(5);
		expect(tempoDistance(126, 120)).toBeCloseTo(5);
	});
	it('treats double and half time as the same tempo', () => {
		expect(tempoDistance(70, 140)).toBe(0);
		expect(tempoDistance(140, 70)).toBe(0);
	});
});

describe('transitionCost', () => {
	it('prefers a close key and tempo', () => {
		const a = { key: '8A', bpm: 124 };
		expect(transitionCost(a, { key: '9A', bpm: 125 })).toBeLessThan(
			transitionCost(a, { key: '3B', bpm: 125 })
		);
		expect(transitionCost(a, { key: '8A', bpm: 124 })).toBe(0);
	});
});

describe('harmonicOrder', () => {
	const t = (id: string, key: string | null, bpm: number | null) => ({ id, key, bpm });
	const point = (x: { key: string | null; bpm: number | null }): MixPoint => x;
	const ids = (xs: { id: string }[]) => xs.map((x) => x.id);

	it('walks the wheel from the first track', () => {
		const tracks = [
			t('a', '8A', 124),
			t('far', '2B', 124),
			t('c', '10A', 124),
			t('b', '9A', 124),
			t('d', '11A', 124)
		];
		expect(ids(harmonicOrder(tracks, point))).toEqual(['a', 'b', 'c', 'd', 'far']);
	});

	it('keeps the opener first and never costs more than the given order', () => {
		const tracks = [
			t('x', '5B', 128),
			t('y', '1A', 90),
			t('z', '6B', 127),
			t('w', '1A', 92),
			t('v', '7B', 126)
		];
		const out = harmonicOrder(tracks, point);
		expect(out[0].id).toBe('x');
		expect(mixCost(out.map(point))).toBeLessThanOrEqual(mixCost(tracks.map(point)));
	});

	it('puts what it cannot place last, in its order', () => {
		const tracks = [
			t('n1', null, null),
			t('a', '8A', 124),
			t('n2', null, null),
			t('b', '8A', 125),
			t('c', '9A', 124)
		];
		const out = ids(harmonicOrder(tracks, point));
		expect(out.slice(-2)).toEqual(['n1', 'n2']);
		expect(out[0]).toBe('a');
	});

	it('leaves short lists alone', () => {
		const tracks = [t('a', '8A', 124), t('b', '1B', 90)];
		expect(ids(harmonicOrder(tracks, point))).toEqual(['a', 'b']);
	});
});
