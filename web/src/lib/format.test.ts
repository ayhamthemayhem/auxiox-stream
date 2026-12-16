import { describe, expect, it } from 'vitest';
import { bytes, creditText, duration, longDuration, relativeTime } from './format';

describe('format', () => {
	it('formats track durations', () => {
		expect(duration(187_000)).toBe('3:07');
		expect(duration(3_723_000)).toBe('1:02:03');
		expect(duration(null)).toBe('');
	});

	it('formats album lengths', () => {
		expect(longDuration(47 * 60_000)).toBe('47 min');
		expect(longDuration(125 * 60_000)).toBe('2 h 5 min');
	});

	it('formats sizes', () => {
		expect(bytes(512)).toBe('512 B');
		expect(bytes(1_500_000)).toBe('1.5 MB');
		expect(bytes(250_000_000_000)).toBe('250 GB');
	});

	it('joins credits with their join phrases', () => {
		expect(
			creditText([
				{ artist_id: 'a', name: 'Mira Sol', credited_as: 'Mira Sol', join_phrase: ' feat. ' },
				{ artist_id: 'b', name: 'Dax Rowan', credited_as: 'Dax Rowan', join_phrase: '' }
			])
		).toBe('Mira Sol feat. Dax Rowan');
	});

	it('describes times relative to now', () => {
		const now = Date.parse('2026-01-01T12:00:00Z');
		expect(relativeTime('2026-01-01T11:59:30Z', now)).toBe('just now');
		expect(relativeTime('2026-01-01T11:00:00Z', now)).toBe('1 h ago');
		expect(relativeTime(null, now)).toBe('never');
	});
});
