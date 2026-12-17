// Liner notes (§6.7 section 4): grouping credits by category, role and person, and the
// "tracks 1–3, 5" ranges of credits that apply to some tracks only.
import type { Schemas } from './api/client';
import { capitalize, partialDate } from './format';

type Credit = Schemas['CreditEntry'];

/** Display order of the categories (§6.3). Unknown categories go last. */
export const CATEGORY_ORDER = [
	'main_artists',
	'writing',
	'performance',
	'production',
	'engineering',
	'studios',
	'artwork',
	'business',
	'other'
];

interface TrackNo {
	prefix: string;
	n: number | null;
	label: string;
}

function parseTrackNo(label: string): TrackNo {
	let m = /^(\d+)-(\d+)$/.exec(label);
	if (m) return { prefix: `${m[1]}-`, n: Number(m[2]), label };
	m = /^([A-Za-z]+)(\d+)$/.exec(label);
	if (m) return { prefix: m[1].toUpperCase(), n: Number(m[2]), label };
	if (/^\d+$/.test(label)) return { prefix: '', n: Number(label), label };
	return { prefix: label, n: null, label };
}

/**
 * Track numbers as printed, compressed into ranges: "tracks 1–3, 5", "track 5",
 * "tracks A1–A3, B2", "tracks 1-1 to 1-3, 2-4" (disc-track numbers use "to").
 */
export function trackRange(numbers: readonly string[]): string {
	const unique = [...new Set(numbers.map((n) => n.trim()).filter(Boolean))];
	if (!unique.length) return '';
	const parsed = unique.map(parseTrackNo);
	const known = parsed
		.filter((p) => p.n !== null)
		.sort(
			(a, b) =>
				a.prefix.localeCompare(b.prefix, undefined, { numeric: true }) || (a.n ?? 0) - (b.n ?? 0)
		);
	const parts: string[] = [];
	let run: TrackNo[] = [];
	const flush = () => {
		if (run.length >= 3) {
			const first = run[0].label;
			const last = run[run.length - 1].label;
			const sep = first.includes('-') ? ' to ' : '–';
			parts.push(`${first}${sep}${last}`);
		} else {
			parts.push(...run.map((r) => r.label));
		}
		run = [];
	};
	for (const p of known) {
		const prev = run[run.length - 1];
		if (prev && (prev.prefix !== p.prefix || prev.n! + 1 !== p.n)) flush();
		run.push(p);
	}
	flush();
	parts.push(...parsed.filter((p) => p.n === null).map((p) => p.label));
	return `${unique.length === 1 ? 'track' : 'tracks'} ${parts.join(', ')}`;
}

/** The role as shown: the instrument for performers ("Bass guitar"), else the role. */
export function roleName(c: { role_label: string; instrument?: string | null }): string {
	return c.instrument ? capitalize(c.instrument) : c.role_label;
}

/** Page of the credited person, label or studio. */
export function creditHref(c: {
	artist_id?: string | null;
	label_id?: string | null;
	place_id?: string | null;
}): string | null {
	if (c.artist_id) return `/artists/${c.artist_id}`;
	if (c.label_id) return `/labels/${c.label_id}`;
	if (c.place_id) return `/places/${c.place_id}`;
	return null;
}

/** "Sep 2010 – Oct 2010", "2010", "from 1999", "until 2015". */
export function dateRange(begin?: string | null, end?: string | null): string {
	const b = partialDate(begin);
	const e = partialDate(end);
	if (b && e) return b === e ? b : `${b} – ${e}`;
	if (b) return `from ${b}`;
	if (e) return `until ${e}`;
	return '';
}

/** The details after a name in a credit line: attributes, track range, studio dates. */
export function creditDetails(c: Credit): string[] {
	const out: string[] = [];
	if (c.credited_as) out.push(`as ${c.credited_as}`);
	out.push(...c.attributes);
	if (c.note) out.push(c.note);
	if (c.track_numbers.length) out.push(trackRange(c.track_numbers));
	if (c.unresolved_tracks) out.push(`tracks “${c.unresolved_tracks}” not found`);
	const dates = dateRange(c.date_begin, c.date_end);
	if (dates) out.push(dates);
	return out;
}

export interface RoleGroup {
	key: string;
	name: string;
	credits: Credit[];
}

export interface CategoryGroup {
	category: string;
	label: string;
	roles: RoleGroup[];
}

function categoryRank(category: string): number {
	const i = CATEGORY_ORDER.indexOf(category);
	return i === -1 ? CATEGORY_ORDER.length : i;
}

/** "By role": categories in §6.3 order, then roles in the order they first appear. */
export function groupByRole(credits: readonly Credit[]): CategoryGroup[] {
	const groups: CategoryGroup[] = [];
	for (const c of credits) {
		let g = groups.find((x) => x.category === c.category);
		if (!g) {
			g = { category: c.category, label: c.category_label, roles: [] };
			groups.push(g);
		}
		const key = `${c.role}|${c.instrument ?? ''}`;
		let r = g.roles.find((x) => x.key === key);
		if (!r) {
			r = { key, name: roleName(c), credits: [] };
			g.roles.push(r);
		}
		r.credits.push(c);
	}
	// A stable sort keeps the server's order inside a category.
	return groups.sort((a, b) => categoryRank(a.category) - categoryRank(b.category));
}

export interface PersonGroup {
	key: string;
	name: string;
	href: string | null;
	credits: Credit[];
}

/** "By person": everyone credited, each with all their roles on the release. */
export function groupByPerson(credits: readonly Credit[]): PersonGroup[] {
	const people: PersonGroup[] = [];
	const ordered = [...credits].sort((a, b) => categoryRank(a.category) - categoryRank(b.category));
	for (const c of ordered) {
		const key = c.artist_id ?? c.label_id ?? c.place_id ?? `name:${c.name}`;
		let p = people.find((x) => x.key === key);
		if (!p) {
			p = { key, name: c.name, href: creditHref(c), credits: [] };
			people.push(p);
		}
		p.credits.push(c);
	}
	return people;
}

/** Credits that name this track (not the ones for the whole release). */
export function trackCredits(credits: readonly Credit[], trackId: string): Credit[] {
	return credits.filter((c) => c.track_ids.includes(trackId));
}

/** Categories whose release-wide credits also describe every track. */
const TRACK_CATEGORIES = new Set([
	'main_artists',
	'writing',
	'performance',
	'production',
	'engineering'
]);

/**
 * Everything credited on one track: its own credits, then the release-wide writing,
 * performance, production and engineering credits that cover all tracks (studios,
 * artwork and business stay with the release).
 */
export function fullTrackCredits(credits: readonly Credit[], trackId: string): Credit[] {
	const own = trackCredits(credits, trackId);
	const wide = credits.filter(
		(c) => !c.track_ids.length && !c.unresolved_tracks && TRACK_CATEGORIES.has(c.category)
	);
	return [...own, ...wide];
}

const SOURCE_SHORT: Record<string, string> = {
	musicbrainz: 'MB',
	discogs: 'Discogs',
	tags: 'Tags',
	user: 'Edited'
};

/** Short source labels for credit lines: MB, Discogs, Tags. */
export function sourceShort(source: string): string {
	return SOURCE_SHORT[source] ?? capitalize(source);
}

/** One line of a track's liner note: who, linked when they have a page, and what they did. */
export interface LinerEntry {
	key: string;
	name: string;
	href: string | null;
	/** Their roles ("Lead vocals, Guitar"), a studio's dates, a label's catalogue number. */
	detail: string;
}

export interface LinerRow {
	key: string;
	/** "Written by", "Recorded at", "Label". */
	label: string;
	entries: LinerEntry[];
}

/** How a credit category reads at the head of a liner-note line. */
const LINER_LABELS: Record<string, string> = {
	writing: 'Written by',
	performance: 'Performed by',
	production: 'Produced by',
	engineering: 'Engineered by'
};

/** A role as one track's liner note prints it: "Guitar", "Vocals (lead, guest)". */
function linerRole(c: Credit): string {
	const name = roleName(c);
	return c.attributes.length ? `${name} (${c.attributes.join(', ')})` : name;
}

/**
 * The liner note of one track, as now playing prints it: everyone credited on the track
 * (its own credits and the release-wide ones that cover every track) grouped by what they
 * did, each person once per line with all their roles; then the studios, with dates; then
 * the label, with catalogue number and year. The track's main artist is already named
 * above, and hidden credits stay out.
 */
export function linerNote(
	release: Pick<Schemas['ReleaseDetail'], 'credits' | 'labels' | 'date'>,
	trackId: string
): LinerRow[] {
	const rows = trackLiner(release.credits, trackId);
	const year = release.date?.slice(0, 4) ?? '';
	const labels = release.labels.filter((l) => l.name);
	if (labels.length) {
		rows.push({
			key: 'label',
			label: labels.length > 1 ? 'Labels' : 'Label',
			entries: labels.map((l, i) => ({
				key: l.id ?? `label:${i}`,
				name: l.name!,
				href: l.id ? `/labels/${l.id}` : null,
				detail: [l.catalog_number, year].filter(Boolean).join(' · ')
			}))
		});
	}
	return rows;
}

/** The people and studios of one track's liner note (no label line): what a tracklist row
 *  shows when its credits are opened. */
export function trackLiner(credits: Credit[], trackId: string): LinerRow[] {
	const visible = credits.filter((c) => !c.hidden);
	const rows: LinerRow[] = [];

	const people = fullTrackCredits(visible, trackId).filter(
		(c) => c.category !== 'main_artists' && c.category !== 'studios'
	);
	for (const group of groupByRole(people)) {
		const credits = group.roles.flatMap((r) => r.credits);
		const entries: LinerEntry[] = [];
		const roles = new Map<string, string[]>();
		for (const c of credits) {
			const key = c.artist_id ?? c.label_id ?? c.place_id ?? `name:${c.name}`;
			let list = roles.get(key);
			if (!list) {
				list = [];
				roles.set(key, list);
				entries.push({ key, name: c.name, href: creditHref(c), detail: '' });
			}
			const role = linerRole(c);
			if (!list.includes(role)) list.push(role);
		}
		for (const e of entries) e.detail = roles.get(e.key)!.join(', ');
		rows.push({
			key: group.category,
			label: LINER_LABELS[group.category] ?? group.label,
			entries
		});
	}

	// Studios: this track's own, else the release's.
	const studios = visible.filter((c) => c.category === 'studios');
	const own = studios.filter((c) => c.track_ids.includes(trackId));
	const places = own.length ? own : studios.filter((c) => !c.track_ids.length);
	for (const role of groupByRole(places).flatMap((g) => g.roles)) {
		rows.push({
			key: `studio:${role.key}`,
			label: role.name,
			entries: role.credits.map((c) => ({
				key: c.id,
				name: c.name,
				href: creditHref(c),
				detail: dateRange(c.date_begin, c.date_end)
			}))
		});
	}

	return rows;
}
