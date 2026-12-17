// Harmonic order for mixing (playlists' "Order for mixing"): each next track sits close on
// the Camelot wheel (the same key, a number either side, or the relative major or minor)
// and close in tempo, so a DJ can blend from one into the next. Greedy from the first
// track with a key, which stays first (the listener chose the opener), then tightened with
// 2-opt. Tracks with a tempo and no key follow, in small tempo steps; tracks with neither
// come last, in their order.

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

/** Orders items for mixing: those with a readable key first, the first of them staying
 *  first; then those with only a tempo, each the closest in tempo to the one before; then
 *  the ones `point` maps to null or to neither, in their order. */
export function harmonicOrder<T>(items: readonly T[], point: (t: T) => MixPoint | null): T[] {
	const placeable: { item: T; p: MixPoint }[] = [];
	const tempoOnly: { item: T; p: MixPoint }[] = [];
	const rest: T[] = [];
	for (const item of items) {
		const p = point(item);
		if (p?.key && parse(p.key)) placeable.push({ item, p });
		else if (p?.bpm) tempoOnly.push({ item, p });
		else rest.push(item);
	}
	const keyed = placeable.length < 3 ? placeable : walk(placeable);
	// The keyless ones: greedy by tempo from where the keyed ones end.
	const tail: { item: T; p: MixPoint }[] = [];
	let last = keyed[keyed.length - 1]?.p;
	while (tempoOnly.length) {
		let best = 0;
		const from = last?.bpm;
		if (from) {
			let bestCost = Infinity;
			tempoOnly.forEach((c, i) => {
				const cost = tempoDistance(from, c.p.bpm ?? NaN);
				if (cost < bestCost) {
					bestCost = cost;
					best = i;
				}
			});
		}
		const next = tempoOnly.splice(best, 1)[0];
		tail.push(next);
		last = next.p;
	}
	return [...keyed.map((x) => x.item), ...tail.map((x) => x.item), ...rest];
}

/** The keyed tracks in mixing order: greedy from the opener, then 2-opt. */
function walk<T>(placeable: { item: T; p: MixPoint }[]): { item: T; p: MixPoint }[] {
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
	return path;
}

function reverse<T>(a: T[], i: number, j: number) {
	for (; i < j; i++, j--) [a[i], a[j]] = [a[j], a[i]];
}

/** What the step from one track to the next is, in words: "Neighbour key · tempo +2 %".
 *  `rough` when the keys clash (three or more steps round the wheel) or the tempo moves
 *  more than 8 %, past what a pitch fader takes comfortably. Null when nothing is known. */
export function transitionNote(
	from: MixPoint | null,
	to: MixPoint | null
): { text: string; rough: boolean } | null {
	if (!from || !to) return null;
	const parts: string[] = [];
	let rough = false;
	const a = from.key ? parse(from.key) : null;
	const b = to.key ? parse(to.key) : null;
	if (a && b) {
		const d = camelotDistance(from.key!, to.key!);
		if (d === 0) parts.push('Same key');
		else if (a.n === b.n) parts.push(b.letter === 'B' ? 'Relative major' : 'Relative minor');
		else if (d === 1) parts.push('Neighbour key');
		else if (d === 2) parts.push('Two steps round the wheel');
		else {
			parts.push(`Keys clash, ${d} steps apart`);
			rough = true;
		}
	} else if (a || b) parts.push('No key to match');
	if (from.bpm && to.bpm && from.bpm > 0 && to.bpm > 0) {
		// Against the tempo as it mixes: double or half time when that is closer.
		const f = [1, 2, 0.5].reduce((best, x) =>
			Math.abs(from.bpm! * x - to.bpm!) < Math.abs(from.bpm! * best - to.bpm!) ? x : best
		);
		const pct = ((to.bpm - from.bpm * f) / (from.bpm * f)) * 100;
		const shift = f === 2 ? ' (double time)' : f === 0.5 ? ' (half time)' : '';
		const r = Math.round(pct);
		parts.push((r === 0 ? 'same tempo' : `tempo ${r > 0 ? '+' : '−'}${Math.abs(r)} %`) + shift);
		if (Math.abs(pct) > 8) rough = true;
	}
	if (!parts.length) return null;
	const text = parts.join(' · ');
	return { text: text[0].toUpperCase() + text.slice(1), rough };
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
