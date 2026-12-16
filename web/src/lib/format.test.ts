import { describe, expect, it } from 'vitest';
import {
	bytes,
	creditText,
	duration,
	lifeSpan,
	longDuration,
	partialDate,
	percent,
	relativeTime,
	sourceName,
	typeLabel,
	yearLine
} from './format';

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

	it('shows the original year and the edition year when they differ', () => {
		expect(yearLine(1998, '2008-03-05')).toBe('1998 · this edition 2008');
		expect(yearLine(1998, '1998-09-07')).toBe('1998');
		expect(yearLine(1998, null)).toBe('1998');
		expect(yearLine(null, '2011')).toBe('2011');
		expect(yearLine(null, null)).toBe('');
	});

	it('formats partial dates', () => {
		expect(partialDate('2010')).toBe('2010');
		expect(partialDate('2010-09')).toBe('Sep 2010');
		expect(partialDate('2011-04-18')).toBe('18 Apr 2011');
		expect(partialDate(null)).toBe('');
	});

	it('labels release types and sources', () => {
		expect(typeLabel('album')).toBe('Album');
		expect(typeLabel('ep')).toBe('EP');
		expect(typeLabel('dj-mix')).toBe('DJ mix');
		expect(sourceName('lastfm')).toBe('Last.fm');
		expect(sourceName('musicbrainz')).toBe('MusicBrainz');
		expect(sourceName('something_new')).toBe('Something new');
	});

	it('describes life spans', () => {
		expect(lifeSpan('2008', '2015')).toBe('2008–2015');
		expect(lifeSpan('2008-05-01', null)).toBe('since 2008');
		expect(lifeSpan('2008', null, true)).toBe('2008–?');
		expect(lifeSpan(null, null)).toBe('');
	});

	it('keeps percentages on one line', () => {
		expect(percent(0.856)).toBe('86\u00a0%');
		expect(percent(1)).toBe('100\u00a0%');
	});
});
