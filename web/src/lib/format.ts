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

/** "47 min", "2 h 5 min" */
export function longDuration(ms: number): string {
	const min = Math.round(ms / 60000);
	if (min < 60) return `${min} min`;
	const h = Math.floor(min / 60);
	return min % 60 ? `${h} h ${min % 60} min` : `${h} h`;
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
