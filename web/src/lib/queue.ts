// The play queue of the minimal M2 player: only tracks with a local file can play.
import type { Schemas } from './api/client';

type Track = Schemas['PlayableTrack'];

/** The playable tracks, and where `start` (an index into `tracks`) ended up. */
export function playableQueue(
	tracks: readonly Track[],
	start = 0
): { queue: Track[]; index: number } {
	const queue: Track[] = [];
	let index = 0;
	tracks.forEach((t, i) => {
		if (!t.file_id) return;
		if (i <= start) index = queue.length;
		queue.push(t);
	});
	// A start track without a file plays the next one that has a file.
	if (tracks[start] && !tracks[start].file_id) {
		const next = tracks.slice(start).find((t) => t.file_id);
		index = next ? queue.indexOf(next) : 0;
	}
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
