import type { Schemas } from './api/client';

/** 3:07, 1:02:03 */
export function duration(ms: number | null | undefined): string {
	if (ms == null || !Number.isFinite(ms)) return '';
	const total = Math.round(ms / 1000);
	const h = Math.floor(total / 3600);
	const m = Math.floor((total % 3600) / 60);
	const s = total % 60;
	const ss = String(s).padStart(2, '0');
	return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`;
}

/** "47 min", "2 h 5 min"; under a minute "40 s", so a short single never reads "0 min". */
export function longDuration(ms: number): string {
	if (ms > 0 && ms < 59_500) return `${Math.max(1, Math.round(ms / 1000))} s`;
	const min = Math.round(ms / 60000);
	if (min < 60) return `${min} min`;
	const h = Math.floor(min / 60);
	return min % 60 ? `${h} h ${min % 60} min` : `${h} h`;
}

/** The last two segments of a folder path, "…/Artist/Album": the part that tells folders
 *  apart, kept whole on narrow screens. */
export function shortPath(path: string): string {
	const parts = path.split(/[/\\]/).filter(Boolean);
	return parts.length > 2 ? `…/${parts.slice(-2).join('/')}` : path;
}

export function bytes(n: number): string {
	const units = ['B', 'KB', 'MB', 'GB', 'TB'];
	let i = 0;
	let v = n;
	while (v >= 1000 && i < units.length - 1) {
		v /= 1000;
		i++;
	}
	return `${v < 10 && i > 0 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}

export function count(n: number, one: string, many = one + 's'): string {
	return `${n.toLocaleString()} ${n === 1 ? one : many}`;
}

/** Joins an artist credit as written: "Mira Sol feat. Dax Rowan". */
export function creditText(credit: Schemas['CreditName'][] | null | undefined): string {
	if (!credit?.length) return '';
	return credit.map((c) => c.credited_as + c.join_phrase).join('');
}

export function relativeTime(iso: string | null | undefined, now = Date.now()): string {
	if (!iso) return 'never';
	const diff = Math.round((now - Date.parse(iso)) / 1000);
	if (diff < 45) return 'just now';
	if (diff < 3600) return `${Math.round(diff / 60)} min ago`;
	if (diff < 86400) return `${Math.round(diff / 3600)} h ago`;
	if (diff < 86400 * 30) return `${Math.round(diff / 86400)} days ago`;
	return new Date(iso).toLocaleDateString();
}

export function plural(n: number, word: string) {
	return n === 1 ? word : word + 's';
}

export function capitalize(s: string): string {
	return s ? s[0].toUpperCase() + s.slice(1) : s;
}

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/** MusicBrainz partial dates: "2010", "Sep 2010", "15 Sep 2010". */
export function partialDate(d: string | null | undefined): string {
	if (!d) return '';
	const m = /^(\d{4})(?:-(\d{2}))?(?:-(\d{2}))?/.exec(d);
	if (!m) return d;
	const [, y, mo, day] = m;
	const month = mo ? MONTHS[Number(mo) - 1] : undefined;
	if (!month) return y;
	return day ? `${Number(day)} ${month} ${y}` : `${month} ${y}`;
}

/** "1998 · this edition 2008": the original year, and the edition's when it differs. */
export function yearLine(
	original: number | null | undefined,
	editionDate: string | null | undefined
): string {
	const edition = editionDate ? Number(editionDate.slice(0, 4)) || null : null;
	if (original && edition && edition !== original) return `${original} · this edition ${edition}`;
	return String(original ?? edition ?? '');
}

const TYPE_LABELS: Record<string, string> = {
	ep: 'EP',
	'dj-mix': 'DJ mix',
	'mixtape/street': 'Mixtape',
	spokenword: 'Spoken word',
	audiobook: 'Audiobook',
	'audio drama': 'Audio drama'
};

/** Release group types as badges: "Album", "EP", "DJ mix". */
export function typeLabel(t: string): string {
	return TYPE_LABELS[t.toLowerCase()] ?? capitalize(t);
}

const LABEL_KINDS: Record<string, string> = {
	'original production': 'Record label',
	'bootleg production': 'Bootleg label',
	'reissue production': 'Reissue label',
	production: 'Record label',
	distributor: 'Distributor',
	holding: 'Holding company',
	imprint: 'Imprint',
	manufacturer: 'Manufacturer',
	publisher: 'Music publisher',
	'rights society': 'Rights society'
};

/** MusicBrainz label types in plain words: "Original Production" → "Record label". */
export function labelKind(t: string | null | undefined): string {
	return (t && LABEL_KINDS[t.toLowerCase()]) || 'Record label';
}

/** "GB" → "United Kingdom"; anything else as it came. */
export function countryName(code: string | null | undefined): string | null {
	if (!code) return null;
	if (!/^[A-Z]{2}$/.test(code)) return code;
	try {
		return new Intl.DisplayNames(['en'], { type: 'region' }).of(code) ?? code;
	} catch {
		return code;
	}
}

/** "2008–2015", "since 2008", "until 2015". */
export function lifeSpan(begin?: string | null, end?: string | null, ended = false): string {
	const b = begin?.slice(0, 4);
	const e = end?.slice(0, 4);
	if (b && e) return b === e ? b : `${b}–${e}`;
	if (b) return ended ? `${b}–?` : `since ${b}`;
	if (e) return `until ${e}`;
	return '';
}

/** 1994 → "1990s". */
export function decadeLabel(decade: number): string {
	return `${decade}s`;
}

export function decadeOf(year: number): number {
	return Math.floor(year / 10) * 10;
}

const SOURCE_NAMES: Record<string, string> = {
	musicbrainz: 'MusicBrainz',
	discogs: 'Discogs',
	tags: 'File tags',
	user: 'Edited',
	wikipedia: 'Wikipedia',
	wikidata: 'Wikidata',
	commons: 'Wikimedia Commons',
	coverartarchive: 'Cover Art Archive',
	lastfm: 'Last.fm',
	listenbrainz: 'ListenBrainz',
	acoustid: 'AcoustID',
	folder: 'Image in the album folder',
	embedded: 'Embedded in the files',
	official: 'Official site',
	bandcamp: 'Bandcamp',
	allmusic: 'AllMusic',
	youtube: 'YouTube',
	soundcloud: 'SoundCloud',
	streaming: 'Streaming'
};

/** Names of metadata sources and link kinds: "MusicBrainz", "Last.fm", "Official site". */
export function sourceName(source: string): string {
	return SOURCE_NAMES[source] ?? capitalize(source.replace(/_/g, ' '));
}

/** "98 %" */
export function percent(x: number): string {
	// English sets the sign tight: "85%".
	return `${Math.round(x * 100)}%`;
}

const CODECS: Record<string, string> = {
	flac: 'FLAC',
	alac: 'ALAC',
	ape: 'APE',
	wavpack: 'WavPack',
	mp3: 'MP3',
	aac: 'AAC',
	opus: 'Opus',
	vorbis: 'Vorbis',
	musepack: 'Musepack',
	speex: 'Speex'
};

/** "44.1", "96", "192": a sample rate in kHz. */
function khz(hz: number): string {
	return String(Math.round(hz / 100) / 10);
}

/** A tempo as people read it: "128", "123.5". Empty when unknown. */
export function formatBpm(bpm: number | null | undefined): string {
	if (bpm == null || !Number.isFinite(bpm) || bpm <= 0) return '';
	const r = Math.round(bpm * 10) / 10;
	return Number.isInteger(r) ? String(r) : r.toFixed(1);
}

/** A tempo in a list column: whole beats ("119"), so the column reads as one kind of number.
 *  The exact tempo shows where one track is looked at (the player, its key popover). */
export function listBpm(bpm: number | null | undefined): string {
	if (bpm == null || !Number.isFinite(bpm) || bpm <= 0) return '';
	return String(Math.round(bpm));
}

/** A file's key and tempo for mixing: "8A · 124 BPM". Empty when neither is known. */
export function mixLine(file: Schemas['FileInfo'] | null | undefined): string {
	const parts: string[] = [];
	if (file?.key) parts.push(file.key.camelot);
	const bpm = formatBpm(file?.tempo?.bpm);
	if (bpm) parts.push(`${bpm} BPM`);
	return parts.join(' · ');
}

/** Where a key or tempo came from, for tooltips: "A minor, from the file's tags". */
export function keyTitle(file: Schemas['FileInfo'] | null | undefined): string {
	const key = file?.key;
	if (!key) return '';
	return `${key.name} (${key.short_name}, Open Key ${key.open_key}), ${key.source === 'tags' ? 'from the file’s tags' : 'detected'}`;
}

/** The server's quality badge for a group of files ("Lossless 16/44.1", "Hi-Res 24/96",
 *  "DSD128", "Lossy", "Mixed") in the player's words: "16 bit · 44.1 kHz". */
export function qualityWords(label: string | null | undefined): string {
	if (!label) return '';
	const pcm = /^(?:Lossless|Hi-Res) (\d+)\/([\d.]+)$/.exec(label);
	if (pcm) return `${pcm[1]} bit · ${pcm[2]} kHz`;
	if (label === 'Mixed') return 'Mixed formats';
	return label;
}

/** What a file really is, for the player's quality line: "FLAC · 24 bit · 96 kHz",
 *  "MP3 · 320 kbps", "DSD128". PCM shows its container (WAV, AIFF). */
export function formatLine(file: Schemas['FileInfo'] | null | undefined): string {
	if (!file) return '';
	if (file.dsd_rate) return `DSD${Math.round(file.dsd_rate / 44100)}`;
	const codec = file.codec ?? '';
	const name = CODECS[codec] ?? file.container.toUpperCase();
	if (!file.lossless) return file.bitrate ? `${name} · ${file.bitrate} kbps` : name;
	const parts = [name];
	if (file.bit_depth) parts.push(`${file.bit_depth} bit`);
	if (file.sample_rate) parts.push(`${khz(file.sample_rate)} kHz`);
	return parts.join(' · ');
}
