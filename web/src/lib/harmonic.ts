// Harmonic order for mixing (playlists' "Order for mixing"): each next track sits close on
// the Camelot wheel (the same key, a number either side, or the relative major or minor)
// and close in tempo, so a DJ can blend from one into the next. Greedy from the first
// track, which stays first (the listener chose the opener), then tightened with 2-opt.

/** What ordering needs to know about a track. */
export interface MixPoint {
	/** Camelot code: "8A". */
	key?: string | null;
	bpm?: number | null;
}

/** Steps round the Camelot wheel: same key 0; a number either side, or the relative
 *  major/minor, 1; both at once or two numbers away, 2; and so on. */
export function camelotDistance(a: string, b: string): number {
	const pa = parse(a);
	const pb = parse(b);
	if (!pa || !pb) return NaN;
	const d = Math.abs(pa.n - pb.n) % 12;
	return Math.min(d, 12 - d) + (pa.letter === pb.letter ? 0 : 1);
}

function parse(code: string): { n: number; letter: string } | null {
	const m = /^0?(\d{1,2})([AB])$/i.exec(code.trim());
	if (!m) return null;
	const n = Number(m[1]);
	return n >= 1 && n <= 12 ? { n, letter: m[2].toUpperCase() } : null;
}

/** How far apart two tempos are, in percent of the slower; double and half time count as
 *  the same tempo (a 70 BPM track mixes into a 140 one). */
export function tempoDistance(a: number, b: number): number {
	if (!(a > 0 && b > 0)) return NaN;
	return Math.min(...[1, 2, 0.5].map((f) => (Math.abs(a * f - b) / Math.min(a * f, b)) * 100));
}

/** Cost of going from one track to the next: one wheel step weighs as much as a 3 % tempo
 *  change. An unknown key or tempo costs as much as a middling one, so known pairs that
 *  fit go first. */
export function transitionCost(from: MixPoint, to: MixPoint): number {
	const k = from.key && to.key ? camelotDistance(from.key, to.key) : NaN;
	const t = from.bpm && to.bpm ? tempoDistance(from.bpm, to.bpm) : NaN;
	return (Number.isNaN(k) ? 2.5 : k) + (Number.isNaN(t) ? 1.5 : Math.min(t, 30) / 3);
}

/** Orders items for mixing. Items `point` maps to null (missing, or with neither key nor
 *  tempo) keep their order after the rest. The first placeable item stays first. */
export function harmonicOrder<T>(items: readonly T[], point: (t: T) => MixPoint | null): T[] {
	const placeable: { item: T; p: MixPoint }[] = [];
	const rest: T[] = [];
	for (const item of items) {
		const p = point(item);
		if (p && (p.key || p.bpm)) placeable.push({ item, p });
		else rest.push(item);
	}
	if (placeable.length < 3) return [...placeable.map((x) => x.item), ...rest];

	// Greedy: from the opener, always the cheapest next (the earlier one on a tie).
	const left = placeable.slice(1);
	const path = [placeable[0]];
	while (left.length) {
		const last = path[path.length - 1].p;
		let best = 0;
		let bestCost = Infinity;
		left.forEach((c, i) => {
			const cost = transitionCost(last, c.p);
			if (cost < bestCost) {
				bestCost = cost;
				best = i;
			}
		});
		path.push(left.splice(best, 1)[0]);
	}

	// 2-opt on the open path with a fixed start: reverse a stretch when that shortens it.
	if (path.length <= 400) {
		const c = (i: number, j: number) => transitionCost(path[i].p, path[j].p);
		let improved = true;
		for (let pass = 0; improved && pass < 20; pass++) {
			improved = false;
			for (let i = 1; i < path.length - 1; i++) {
				for (let j = i + 1; j < path.length; j++) {
					// Edges (i-1 → i) and (j → j+1) become (i-1 → j) and (i → j+1).
					const before = c(i - 1, i) + (j + 1 < path.length ? c(j, j + 1) : 0);
					const after = c(i - 1, j) + (j + 1 < path.length ? c(i, j + 1) : 0);
					if (after < before - 1e-9) {
						reverse(path, i, j);
						improved = true;
					}
				}
			}
		}
	}
	return [...path.map((x) => x.item), ...rest];
}

function reverse<T>(a: T[], i: number, j: number) {
	for (; i < j; i++, j--) [a[i], a[j]] = [a[j], a[i]];
}

/** Total cost of an order, to tell whether reordering helped. */
export function mixCost(points: readonly (MixPoint | null)[]): number {
	let total = 0;
	for (let i = 1; i < points.length; i++) {
		const a = points[i - 1];
		const b = points[i];
		if (a && b) total += transitionCost(a, b);
	}
	return total;
}
