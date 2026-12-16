// A minimal player for "play all" lists (M2): one <audio> element playing the original
// files through /api/v1/stream. Milestone M3 replaces it with the gapless engine and the
// server-side queue.
import { streamUrl, type Schemas } from '#lib/api/client.js';
import { playableQueue, shuffled } from '#lib/queue.js';

type Track = Schemas['PlayableTrack'];

const VOLUME_KEY = 'auxiox.volume';

class Player {
	queue = $state<Track[]>([]);
	index = $state(-1);
	playing = $state(false);
	/** Seconds. */
	position = $state(0);
	duration = $state(0);
	error = $state<string | null>(null);
	/** 0 to 1, kept between visits. */
	volume = $state(1);
	muted = $state(false);
	#audio: HTMLAudioElement | null = null;

	get current(): Track | null {
		return this.queue[this.index] ?? null;
	}

	get hasNext() {
		return this.index >= 0 && this.index < this.queue.length - 1;
	}

	get hasPrev() {
		return this.index > 0;
	}

	/** Connects the layout's <audio> element; returns the cleanup. */
	attach(el: HTMLAudioElement) {
		this.#audio = el;
		const saved = Number(localStorage.getItem(VOLUME_KEY));
		if (localStorage.getItem(VOLUME_KEY) !== null && saved >= 0 && saved <= 1) this.volume = saved;
		el.volume = this.volume;
		const on = (type: string, f: () => void) => {
			el.addEventListener(type, f);
			return () => el.removeEventListener(type, f);
		};
		const off = [
			on('play', () => (this.playing = true)),
			on('pause', () => (this.playing = false)),
			on('timeupdate', () => (this.position = el.currentTime)),
			on('durationchange', () => {
				if (Number.isFinite(el.duration)) this.duration = el.duration;
			}),
			on('ended', () => {
				if (this.hasNext) this.#load(this.index + 1);
				else this.playing = false;
			}),
			on('error', () => {
				if (!el.getAttribute('src')) return;
				this.playing = false;
				this.error = 'This file cannot be played in this browser.';
			})
		];
		return () => {
			off.forEach((f) => f());
			if (this.#audio === el) this.#audio = null;
		};
	}

	/** Replaces the queue and plays from `start` (tracks without a local file are skipped). */
	play(tracks: readonly Track[], start = 0) {
		const { queue, index } = playableQueue(tracks, start);
		this.queue = queue;
		if (queue.length) this.#load(index);
		else this.stop();
	}

	shuffle(tracks: readonly Track[]) {
		this.play(shuffled(tracks.filter((t) => t.file_id)));
	}

	toggle() {
		const a = this.#audio;
		if (!a || !this.current) return;
		if (a.paused) this.#start();
		else a.pause();
	}

	next() {
		if (this.hasNext) this.#load(this.index + 1);
	}

	/** Back to the start of the track, or to the previous one in the first 3 seconds. */
	prev() {
		if (this.position > 3 || !this.hasPrev) this.seek(0);
		else this.#load(this.index - 1);
	}

	setVolume(v: number) {
		this.volume = Math.min(1, Math.max(0, v));
		this.muted = this.volume === 0;
		if (this.#audio) {
			this.#audio.volume = this.volume;
			this.#audio.muted = this.muted;
		}
		localStorage.setItem(VOLUME_KEY, String(this.volume));
	}

	toggleMute() {
		this.muted = !this.muted;
		if (this.#audio) this.#audio.muted = this.muted;
		if (!this.muted && this.volume === 0) this.setVolume(0.5);
	}

	seek(seconds: number) {
		if (this.#audio) this.#audio.currentTime = seconds;
		this.position = seconds;
	}

	stop() {
		const a = this.#audio;
		if (a) {
			a.pause();
			a.removeAttribute('src');
			a.load();
		}
		this.queue = [];
		this.index = -1;
		this.playing = false;
		this.position = 0;
		this.duration = 0;
		this.error = null;
	}

	#load(i: number) {
		this.index = i;
		this.error = null;
		this.position = 0;
		const t = this.current;
		this.duration = (t?.length_ms ?? 0) / 1000;
		const a = this.#audio;
		if (!a || !t?.file_id) return;
		a.src = streamUrl(t.file_id);
		this.#start();
	}

	#start() {
		this.#audio?.play().catch((e: unknown) => {
			// A newer load() interrupts the previous play(): not an error.
			if (e instanceof DOMException && e.name === 'AbortError') return;
			this.playing = false;
			this.error =
				e instanceof DOMException && e.name === 'NotAllowedError'
					? 'Press play to start.'
					: 'This file cannot be played in this browser.';
		});
	}
}

export const player = new Player();
