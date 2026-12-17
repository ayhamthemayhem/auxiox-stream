// Review queue helpers (§6.5): duration and title differences in the track alignment
// view, and the user's file ↔ track pairing (REV-003).
import type { Schemas } from './api/client';
import { partialDate } from './format';

export interface Fact {
	text: string;
	/** Not the same on every candidate: what tells them apart. */
	differs: boolean;
}

/** A candidate's edition facts (date, country, label, format, tracks, barcode, status),
 *  each marked when the candidates disagree on it. */
export function candidateFacts(
	c: Schemas['Candidate'],
	all: readonly Schemas['Candidate'][]
): Fact[] {
	const fields: ((x: Schemas['Candidate']) => string)[] = [
		(x) => partialDate(x.date),
		(x) => x.country ?? '',
		(x) => x.labels.join(', '),
		(x) => x.formats.join(' + '),
		(x) => `${x.track_count} tracks`,
		(x) => (x.barcode ? `barcode ${x.barcode}` : ''),
		(x) => x.status ?? ''
	];
	return fields.map((f) => ({ text: f(c), differs: differs(all, f) })).filter((fact) => fact.text);
}

/** Whether `field` takes more than one value across the candidates. */
export function differs<T>(all: readonly T[], field: (x: T) => string | null | undefined): boolean {
	return all.length > 1 && new Set(all.map((x) => field(x) ?? '')).size > 1;
}

/** "+2.0 s", "−1.5 s", "0 s"; empty when unknown. */
export function diffSeconds(ms: number | null | undefined): string {
	if (ms == null || !Number.isFinite(ms)) return '';
	const s = Math.round(ms / 100) / 10;
	if (s === 0) return '0 s';
	return `${s > 0 ? '+' : '−'}${Math.abs(s).toFixed(1)} s`;
}

/** Within 3 s is good, within 10 s weak (§6.4 step 5). */
export function diffLevel(ms: number | null | undefined): 'good' | 'weak' | 'bad' | 'none' {
	if (ms == null || !Number.isFinite(ms)) return 'none';
	const a = Math.abs(ms);
	return a <= 3000 ? 'good' : a <= 10000 ? 'weak' : 'bad';
}

export interface Segment {
	text: string;
	same: boolean;
}

const norm = (w: string) =>
	w
		.normalize('NFKD')
		.replace(/[̀-ͯ]/g, '')
		.toLowerCase()
		.replace(/[^\p{L}\p{N}]/gu, '');

/**
 * Splits `to` into runs that also appear in `from` (same: true) and runs that differ,
 * word by word (case, accents and punctuation ignored), for highlighting.
 */
export function titleDiff(from: string, to: string): Segment[] {
	const a = from.split(/\s+/).map(norm).filter(Boolean);
	const tokens = to.split(/(\s+)/).filter((t) => t !== '');
	const words = tokens.filter((t) => !/^\s+$/.test(t));
	const b = words.map(norm);
	// Longest common subsequence of the normalised words.
	const dp: number[][] = Array.from({ length: a.length + 1 }, () =>
		Array<number>(b.length + 1).fill(0)
	);
	for (let i = a.length - 1; i >= 0; i--)
		for (let j = b.length - 1; j >= 0; j--)
			dp[i][j] = a[i] === b[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
	const same = new Set<number>();
	for (let i = 0, j = 0; i < a.length && j < b.length;) {
		if (a[i] === b[j]) {
			same.add(j);
			i++;
			j++;
		} else if (dp[i + 1][j] >= dp[i][j + 1]) i++;
		else j++;
	}
	const out: Segment[] = [];
	let w = 0;
	for (const t of tokens) {
		const isSpace = /^\s+$/.test(t);
		// Spaces take the state of the word before them, so a changed word keeps its gap.
		const s = isSpace ? (out[out.length - 1]?.same ?? true) : same.has(w++) || b[w - 1] === '';
		const last = out[out.length - 1];
		if (last && last.same === s) last.text += t;
		else out.push({ text: t, same: s });
	}
	return out;
}

/** Track index per file from the matcher's alignment; `null` = extra file. */
export function initialAssignments(
	fileCount: number,
	alignment: readonly Schemas['AlignedPair'][]
): (number | null)[] {
	const out: (number | null)[] = Array<number | null>(fileCount).fill(null);
	for (const p of alignment) if (p.file >= 0 && p.file < fileCount) out[p.file] = p.track;
	return out;
}

/**
 * Gives `track` to `file`. A file that had that track takes the file's old track
 * (a swap), so no track is assigned twice.
 */
export function assignTrack(
	assign: readonly (number | null)[],
	file: number,
	track: number | null
): (number | null)[] {
	const out = [...assign];
	const old = out[file];
	if (track !== null) {
		const other = out.indexOf(track);
		if (other !== -1 && other !== file) out[other] = old ?? null;
	}
	out[file] = track;
	return out;
}

/** Candidate tracks no file is assigned to. */
export function unassignedTracks(assign: readonly (number | null)[], trackCount: number): number[] {
	const used = new Set(assign.filter((t): t is number => t !== null));
	return Array.from({ length: trackCount }, (_, i) => i).filter((i) => !used.has(i));
}

export function sameAssignments(
	a: readonly (number | null)[],
	b: readonly (number | null)[]
): boolean {
	return a.length === b.length && a.every((x, i) => x === b[i]);
}

export function toFileAssignments(
	files: readonly Schemas['ReviewFile'][],
	assign: readonly (number | null)[]
): Schemas['FileAssignment'][] {
	return files.map((f, i) => ({ file_id: f.id, track: assign[i] ?? null }));
}
