import { describe, expect, it } from 'vitest';
import { insertAfter, moveItem, playableQueue, removeAt, shuffled } from './queue';

const t = (id: string, file: boolean) => ({
	track_id: id,
	release_id: 'r',
	album_id: 'a',
	release_title: 'Album',
	title: id,
	disc: 1,
	position: 1,
	file_id: file ? `f-${id}` : null
});

describe('play queue', () => {
	const tracks = [t('a', true), t('b', false), t('c', true), t('d', true)];

	it('skips tracks without a file', () => {
		expect(playableQueue(tracks).queue.map((x) => x.track_id)).toEqual(['a', 'c', 'd']);
		expect(playableQueue(tracks, 0).index).toBe(0);
	});

	it('starts at the chosen track', () => {
		expect(playableQueue(tracks, 2).index).toBe(1);
		expect(playableQueue(tracks, 3).index).toBe(2);
	});

	it('starts at the next playable track when the chosen one has no file', () => {
		expect(playableQueue(tracks, 1).index).toBe(1);
	});

	it('skips tracks this browser cannot play', () => {
		const out = playableQueue(tracks, 0, (x) => !!x.file_id && x.track_id !== 'a');
		expect(out.queue.map((x) => x.track_id)).toEqual(['c', 'd']);
		expect(out.index).toBe(0);
	});

	it('is empty when nothing can play', () => {
		expect(playableQueue(tracks, 0, () => false)).toEqual({ queue: [], index: 0 });
	});

	it('shuffles every item once', () => {
		const out = shuffled([1, 2, 3, 4], () => 0);
		expect(out).toHaveLength(4);
		expect([...out].sort()).toEqual([1, 2, 3, 4]);
	});
});

describe('queue edits', () => {
	const q = ['a', 'b', 'c', 'd'];

	it('plays next right after the current track', () => {
		expect(insertAfter(q, 1, ['x', 'y'])).toEqual(['a', 'b', 'x', 'y', 'c', 'd']);
		expect(insertAfter([], -1, ['x'])).toEqual(['x']);
	});

	it('keeps the current track when removing others', () => {
		expect(removeAt(q, 2, 0)).toEqual({ queue: ['b', 'c', 'd'], index: 1 });
		expect(removeAt(q, 2, 3)).toEqual({ queue: ['a', 'b', 'c'], index: 2 });
	});

	it('makes the next track current when removing the current one', () => {
		expect(removeAt(q, 1, 1)).toEqual({ queue: ['a', 'c', 'd'], index: 1 });
		expect(removeAt(q, 3, 3)).toEqual({ queue: ['a', 'b', 'c'], index: 2 });
		expect(removeAt(['a'], 0, 0)).toEqual({ queue: [], index: -1 });
	});

	it('follows the current track when moving', () => {
		expect(moveItem(q, 1, 1, 3)).toEqual({ queue: ['a', 'c', 'd', 'b'], index: 3 });
		expect(moveItem(q, 2, 0, 3)).toEqual({ queue: ['b', 'c', 'd', 'a'], index: 1 });
		expect(moveItem(q, 1, 3, 0)).toEqual({ queue: ['d', 'a', 'b', 'c'], index: 2 });
		expect(moveItem(q, 1, 2, 3)).toEqual({ queue: ['a', 'b', 'd', 'c'], index: 1 });
	});
});
