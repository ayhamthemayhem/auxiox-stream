// Which files this browser can play. Only original files stream for now (STR-001); the
// transcoding profiles that let every browser play DSD, WavPack, APE or Musepack come with
// M3 (STR-002). Until then Play must not light up for a file the browser cannot decode.
import type { Schemas } from './api/client';

type File = Pick<Schemas['FileInfo'], 'container' | 'codec' | 'dsd_rate'>;

/** Asks the browser whether it can play a MIME type ("", "maybe" or "probably"). */
export type Probe = (mime: string) => string;

/** The MIME type to ask the browser about, or null when no browser plays the format. */
export function mimeFor(file: File): string | null {
	if (file.dsd_rate || file.codec === 'dsd') return null;
	const container = file.container.toLowerCase();
	switch (file.codec) {
		case 'flac':
			return container === 'flac' ? 'audio/flac' : 'audio/mp4; codecs="flac"';
		case 'mp3':
			return 'audio/mpeg';
		case 'aac':
			return 'audio/mp4; codecs="mp4a.40.2"';
		case 'alac':
			return 'audio/mp4; codecs="alac"';
		case 'opus':
			return container === 'webm' ? 'audio/webm; codecs="opus"' : 'audio/ogg; codecs="opus"';
		case 'vorbis':
			return 'audio/ogg; codecs="vorbis"';
		case 'pcm':
			return container.startsWith('aif') ? 'audio/aiff' : 'audio/wav';
		default:
			// WavPack, APE, Musepack, Speex: no browser decodes them.
			return null;
	}
}

let element: HTMLAudioElement | null = null;
const cache = new Map<string, boolean>();

function browserProbe(mime: string): string {
	if (typeof document === 'undefined') return 'maybe';
	element ??= document.createElement('audio');
	return element.canPlayType(mime);
}

/** Whether this browser can play the file. */
export function canPlay(file: File | null | undefined, probe: Probe = browserProbe): boolean {
	if (!file) return false;
	const mime = mimeFor(file);
	if (!mime) return false;
	if (probe !== browserProbe) return probe(mime) !== '';
	let ok = cache.get(mime);
	if (ok === undefined) {
		ok = probe(mime) !== '';
		cache.set(mime, ok);
	}
	return ok;
}

/** A track can play when it has a local file this browser decodes. */
export function canPlayTrack(
	t: { file_id?: string | null; file?: File | null },
	probe?: Probe
): boolean {
	return !!t.file_id && canPlay(t.file, probe);
}

/**
 * Why nothing here can play, in words for the listener: "This browser can't play DSD128
 * files." Empty when the reason is simply that no file is in the library.
 */
export function notPlayableReason(formats: readonly string[]): string {
	const names = [...new Set(formats.filter(Boolean))];
	if (!names.length) return '';
	const list =
		names.length === 1 ? names[0] : `${names.slice(0, -1).join(', ')} or ${names.at(-1)}`;
	return `This browser can't play ${list} files. Auxiox can't convert them for the browser yet.`;
}
