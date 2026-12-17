import { describe, expect, it } from 'vitest';
import type { Schemas } from './api/client';
import {
	bytes,
	creditText,
	duration,
	formatBpm,
	listBpm,
	formatLine,
	keyTitle,
	lifeSpan,
	mixLine,
	longDuration,
	partialDate,
	percent,
	qualityWords,
	relativeTime,
	shortPath,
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
		expect(longDuration(40_000)).toBe('40 s');
		expect(longDuration(300)).toBe('1 s');
		expect(longDuration(0)).toBe('0 min');
		expect(longDuration(59_600)).toBe('1 min');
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
		expect(percent(0.856)).toBe('86%');
		expect(percent(1)).toBe('100%');
	});
});

describe('formatLine', () => {
	const file = (f: Partial<Schemas['FileInfo']>): Schemas['FileInfo'] => ({
		id: 'f',
		container: 'flac',
		codec: 'flac',
		lossless: true,
		duration_ms: 1000,
		size: 1,
		quality: '',
		...f
	});

	it('names the codec, bit depth and sample rate of lossless files', () => {
		expect(formatLine(file({ bit_depth: 24, sample_rate: 96000 }))).toBe('FLAC · 24 bit · 96 kHz');
		expect(formatLine(file({ bit_depth: 16, sample_rate: 44100 }))).toBe(
			'FLAC · 16 bit · 44.1 kHz'
		);
	});

	it('shows PCM as its container and lossy files with their bitrate', () => {
		expect(
			formatLine(file({ container: 'wav', codec: 'pcm', bit_depth: 24, sample_rate: 192000 }))
		).toBe('WAV · 24 bit · 192 kHz');
		expect(
			formatLine(file({ codec: 'mp3', container: 'mp3', lossless: false, bitrate: 320 }))
		).toBe('MP3 · 320 kbps');
	});

	it('names DSD by its rate', () => {
		expect(formatLine(file({ codec: 'dsd', container: 'dsf', dsd_rate: 5644800 }))).toBe('DSD128');
	});

	it('is empty without a file', () => {
		expect(formatLine(null)).toBe('');
	});
});

describe('tempo and key', () => {
	const file = (f: Partial<Schemas['FileInfo']>): Schemas['FileInfo'] => ({
		id: 'f',
		container: 'flac',
		codec: 'flac',
		lossless: true,
		duration_ms: 1000,
		size: 1,
		quality: '',
		...f
	});
	const am = {
		code: 21,
		camelot: '8A',
		open_key: '1m',
		name: 'A minor',
		short_name: 'Am',
		source: 'analysis' as const
	};

	it('reads tempo to a tenth, dropping a whole number’s decimals', () => {
		expect(formatBpm(128)).toBe('128');
		expect(formatBpm(123.96)).toBe('124');
		expect(formatBpm(123.45)).toBe('123.5');
		expect(formatBpm(null)).toBe('');
		expect(formatBpm(0)).toBe('');
		expect(listBpm(118.5)).toBe('119');
		expect(listBpm(124)).toBe('124');
		expect(listBpm(null)).toBe('');
	});

	it('joins key and tempo for mixing', () => {
		expect(mixLine(file({ key: am, tempo: { bpm: 124.02, source: 'analysis' } }))).toBe(
			'8A · 124 BPM'
		);
		expect(mixLine(file({ key: am }))).toBe('8A');
		expect(mixLine(file({ tempo: { bpm: 90, source: 'tags' } }))).toBe('90 BPM');
		expect(mixLine(file({}))).toBe('');
		expect(mixLine(null)).toBe('');
	});

	it('says where a key came from', () => {
		expect(keyTitle(file({ key: am }))).toBe('A minor (Am, Open Key 1m), detected');
		expect(keyTitle(file({ key: { ...am, source: 'tags' } }))).toContain('from the file’s tags');
	});
});

describe('shortPath', () => {
	it('keeps the last two segments', () => {
		expect(shortPath('/music/Artist/2011 - Album')).toBe('…/Artist/2011 - Album');
		expect(shortPath('D:\\Music\\Artist\\Album\\')).toBe('…/Artist/Album');
		expect(shortPath('Artist/Album')).toBe('Artist/Album');
	});
});

describe('qualityWords', () => {
	it('says a PCM badge the way the player does', () => {
		expect(qualityWords('Lossless 16/44.1')).toBe('16 bit · 44.1 kHz');
		expect(qualityWords('Hi-Res 24/352.8')).toBe('24 bit · 352.8 kHz');
	});
	it('keeps DSD and lossy as they are and names a mix', () => {
		expect(qualityWords('DSD128')).toBe('DSD128');
		expect(qualityWords('Lossy')).toBe('Lossy');
		expect(qualityWords('Mixed')).toBe('Mixed formats');
		expect(qualityWords(null)).toBe('');
	});
});
