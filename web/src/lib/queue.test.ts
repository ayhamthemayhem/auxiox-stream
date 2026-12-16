import { describe, expect, it } from 'vitest';
import { playableQueue, shuffled } from './queue';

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

	it('shuffles every item once', () => {
		const out = shuffled([1, 2, 3, 4], () => 0);
		expect(out).toHaveLength(4);
		expect([...out].sort()).toEqual([1, 2, 3, 4]);
	});
});
