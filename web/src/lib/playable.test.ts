import { describe, expect, it } from 'vitest';
import { canPlay, canPlayTrack, mimeFor, notPlayableReason } from './playable';

// A browser like desktop Chrome: FLAC, MP3, AAC, Opus, Vorbis, WAV; no ALAC, AIFF.
const chrome = (mime: string) =>
	['audio/flac', 'audio/mpeg', 'audio/mp4; codecs="mp4a.40.2"', 'audio/ogg; codecs="opus"']
		.concat(['audio/ogg; codecs="vorbis"', 'audio/wav'])
		.includes(mime)
		? 'probably'
		: '';

const f = (container: string, codec: string, dsd_rate: number | null = null) => ({
	container,
	codec,
	dsd_rate
});

describe('playable formats', () => {
	it('asks the browser about the codec in its container', () => {
		expect(mimeFor(f('flac', 'flac'))).toBe('audio/flac');
		expect(mimeFor(f('m4a', 'alac'))).toBe('audio/mp4; codecs="alac"');
		expect(mimeFor(f('opus', 'opus'))).toBe('audio/ogg; codecs="opus"');
		expect(mimeFor(f('aiff', 'pcm'))).toBe('audio/aiff');
		expect(mimeFor(f('wav', 'pcm'))).toBe('audio/wav');
	});

	it('never offers DSD, WavPack, APE or Musepack to the browser', () => {
		expect(mimeFor(f('dsf', 'dsd', 5644800))).toBeNull();
		expect(mimeFor(f('wv', 'wavpack'))).toBeNull();
		expect(mimeFor(f('ape', 'ape'))).toBeNull();
		expect(mimeFor(f('mpc', 'musepack'))).toBeNull();
	});

	it('follows what the browser says', () => {
		expect(canPlay(f('flac', 'flac'), chrome)).toBe(true);
		expect(canPlay(f('m4a', 'alac'), chrome)).toBe(false);
		expect(canPlay(f('dsf', 'dsd', 5644800), chrome)).toBe(false);
		expect(canPlay(null, chrome)).toBe(false);
	});

	it('needs a file id too', () => {
		expect(canPlayTrack({ file_id: 'x', file: f('flac', 'flac') }, chrome)).toBe(true);
		expect(canPlayTrack({ file_id: null, file: f('flac', 'flac') }, chrome)).toBe(false);
	});

	it('explains in plain words', () => {
		expect(notPlayableReason(['DSD128', 'DSD128'])).toBe(
			"This browser can't play DSD128 files. Auxiox can't convert them for the browser yet."
		);
		expect(notPlayableReason(['DSD64', 'WavPack', 'APE'])).toContain('DSD64, WavPack or APE files');
		expect(notPlayableReason([])).toBe('');
	});
});
