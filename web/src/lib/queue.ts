// The play queue's pure parts: which tracks can play, and edits that keep the current
// index pointing at the same track. The player store holds the state.
import type { Schemas } from './api/client';

type Track = Schemas['PlayableTrack'];

const hasFile = (t: Track) => !!t.file_id;

/**
 * The playable tracks, and where `start` (an index into `tracks`) ended up. A start track
 * that cannot play starts the next one that can.
 */
export function playableQueue(
	tracks: readonly Track[],
	start = 0,
	playable: (t: Track) => boolean = hasFile
): { queue: Track[]; index: number } {
	const queue: Track[] = [];
	let index = -1;
	tracks.forEach((t, i) => {
		if (!playable(t)) return;
		if (i >= start && index < 0) index = queue.length;
		queue.push(t);
	});
	if (index < 0) index = Math.max(0, queue.length - 1);
	return { queue, index };
}

/** Fisher–Yates shuffle; `random` is injectable for tests. */
export function shuffled<T>(items: readonly T[], random = Math.random): T[] {
	const out = [...items];
	for (let i = out.length - 1; i > 0; i--) {
		const j = Math.floor(random() * (i + 1));
		[out[i], out[j]] = [out[j], out[i]];
	}
	return out;
}

/** Inserts `items` right after `index` ("play next"). */
export function insertAfter<T>(queue: readonly T[], index: number, items: readonly T[]): T[] {
	const at = Math.min(Math.max(index + 1, 0), queue.length);
	return [...queue.slice(0, at), ...items, ...queue.slice(at)];
}

/** Removes the item at `at`; the current index follows the track it pointed at. */
export function removeAt<T>(
	queue: readonly T[],
	index: number,
	at: number
): { queue: T[]; index: number } {
	if (at < 0 || at >= queue.length) return { queue: [...queue], index };
	const out = [...queue.slice(0, at), ...queue.slice(at + 1)];
	// Removing the current track makes the next one current (or the last one).
	const next = at < index ? index - 1 : at === index ? Math.min(index, out.length - 1) : index;
	return { queue: out, index: out.length ? next : -1 };
}

/** Moves the item at `from` to `to`; the current index follows its track. */
export function moveItem<T>(
	queue: readonly T[],
	index: number,
	from: number,
	to: number
): { queue: T[]; index: number } {
	if (from === to || from < 0 || from >= queue.length) return { queue: [...queue], index };
	const target = Math.min(Math.max(to, 0), queue.length - 1);
	const out = [...queue];
	const [item] = out.splice(from, 1);
	out.splice(target, 0, item);
	let next = index;
	if (from === index) next = target;
	else if (from < index && target >= index) next = index - 1;
	else if (from > index && target <= index) next = index + 1;
	return { queue: out, index: next };
}
