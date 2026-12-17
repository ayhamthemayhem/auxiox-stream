// The PWA's player until M3: one <audio> element playing original files through
// /api/v1/stream, with a queue the listener can see and edit, kept in this browser between
// visits and shown on the lock screen (Media Session, PB-006). M3 moves the queue to the
// server (Q-001) and replaces the element with the gapless engine.
import { imageUrl, streamUrl, type Schemas } from '#lib/api/client.js';
import { formatLine } from '#lib/format.js';
import { canPlayTrack, notPlayableReason } from '#lib/playable.js';
import { insertAfter, moveItem, playableQueue, removeAt, shuffled } from '#lib/queue.js';
import { toast } from './toast.svelte.js';

type Track = Schemas['PlayableTrack'];

/** Where the queue came from, for "Playing from …" (Q-002). */
export interface PlayContext {
	label: string;
	href?: string;
}

const VOLUME_KEY = 'auxiox.volume';
const QUEUE_KEY = 'auxiox.queue';
const POSITION_KEY = 'auxiox.queue.position';
/** The most tracks kept between visits, around the current one. */
const SAVED_MAX = 1000;

interface Saved {
	v: 1;
	user: string;
	queue: Track[];
	index: number;
	context: PlayContext | null;
}

interface Snapshot {
	queue: Track[];
	index: number;
	position: number;
	context: PlayContext | null;
}

/** "FLAC", "DSD128", "WavPack": the format family without its numbers. */
function formatName(t: Track | null | undefined): string {
	return formatLine(t?.file).split(' · ')[0] ?? '';
}

function quoted(title: string | undefined): string {
	return title ? `“${title}”` : 'this track';
}

function tracksLabel(tracks: readonly Track[]): string {
	return tracks.length === 1 ? quoted(tracks[0].title) : `${tracks.length} tracks`;
}

class Player {
	queue = $state<Track[]>([]);
	index = $state(-1);
	context = $state<PlayContext | null>(null);
	playing = $state(false);
	/** Seconds. */
	position = $state(0);
	duration = $state(0);
	error = $state<string | null>(null);
	/** The current track could not be played: nothing is lit as playing. */
	failed = $state(false);
	/** 0 to 1, kept between visits. */
	volume = $state(1);
	muted = $state(false);
	#audio: HTMLAudioElement | null = null;
	#user: string | null = null;
	#positionSavedAt = 0;
	#positionStateAt = 0;
	/** Where to continue once a restored track has loaded. */
	#resumeAt = 0;

	get current(): Track | null {
		return this.queue[this.index] ?? null;
	}

	get hasNext() {
		return this.index >= 0 && this.index < this.queue.length - 1;
	}

	get hasPrev() {
		return this.index > 0;
	}

	/** Whether this track is the one loaded (playing or paused) and it did not fail. */
	isCurrent(trackId: string | null | undefined) {
		return !!trackId && !this.failed && this.current?.track_id === trackId;
	}

	/** Connects the layout's <audio> element for this user; returns the cleanup. */
	attach(el: HTMLAudioElement, user: string) {
		this.#audio = el;
		this.#user = user;
		const saved = Number(localStorage.getItem(VOLUME_KEY));
		if (localStorage.getItem(VOLUME_KEY) !== null && saved >= 0 && saved <= 1) this.volume = saved;
		el.volume = this.volume;
		const on = (target: EventTarget, type: string, f: () => void) => {
			target.addEventListener(type, f);
			return () => target.removeEventListener(type, f);
		};
		const off = [
			on(el, 'play', () => {
				this.playing = true;
				this.#playbackState();
			}),
			on(el, 'pause', () => {
				this.playing = false;
				this.#playbackState();
				this.#savePosition(true);
			}),
			on(el, 'timeupdate', () => {
				this.position = el.currentTime;
				this.#savePosition();
				this.#positionState();
			}),
			on(el, 'durationchange', () => {
				if (Number.isFinite(el.duration)) this.duration = el.duration;
				this.#positionState(true);
			}),
			on(el, 'loadedmetadata', () => {
				if (this.#resumeAt > 0 && this.#resumeAt < el.duration) el.currentTime = this.#resumeAt;
				this.#resumeAt = 0;
			}),
			on(el, 'ended', () => {
				if (this.hasNext) this.#load(this.index + 1);
				else this.playing = false;
			}),
			on(el, 'error', () => {
				if (el.getAttribute('src')) this.#fail(el.error);
			}),
			on(window, 'pagehide', () => this.#savePosition(true))
		];
		this.#mediaHandlers();
		this.#restore();
		return () => {
			off.forEach((f) => f());
			if (this.#audio === el) this.#audio = null;
		};
	}

	/**
	 * Replaces the queue and plays from `start`. Tracks without a local file, or in a format
	 * this browser cannot decode, are left out.
	 */
	play(tracks: readonly Track[], start = 0, context: PlayContext | null = null) {
		const { queue, index } = playableQueue(tracks, start, (t) => canPlayTrack(t));
		if (!queue.length) {
			this.#nothingPlayable(tracks);
			return;
		}
		this.queue = queue;
		this.context = context;
		this.#load(index);
	}

	/** Plays from `start`, or pauses and resumes when that track is already the current one. */
	playOrToggle(tracks: readonly Track[], start = 0, context: PlayContext | null = null) {
		if (this.isCurrent(tracks[start]?.track_id)) this.toggle();
		else this.play(tracks, start, context);
	}

	shuffle(tracks: readonly Track[], context: PlayContext | null = null) {
		const ok = tracks.filter((t) => canPlayTrack(t));
		if (!ok.length) this.#nothingPlayable(tracks);
		else this.play(shuffled(ok), 0, context);
	}

	/** Puts the tracks right after the current one. */
	playNext(tracks: readonly Track[]) {
		const ok = tracks.filter((t) => canPlayTrack(t));
		if (!ok.length) return this.#nothingPlayable(tracks);
		if (!this.current) return this.play(ok);
		this.queue = insertAfter(this.queue, this.index, ok);
		this.#save();
		toast.show(`${capitalised(tracksLabel(ok))} will play next.`);
	}

	/** Adds the tracks at the end of the queue. */
	addToQueue(tracks: readonly Track[]) {
		const ok = tracks.filter((t) => canPlayTrack(t));
		if (!ok.length) return this.#nothingPlayable(tracks);
		if (!this.current) return this.play(ok);
		this.queue = [...this.queue, ...ok];
		this.#save();
		toast.show(`Added ${tracksLabel(ok)} to the queue.`);
	}

	/** Plays the queue item at `i`. */
	jump(i: number) {
		if (i >= 0 && i < this.queue.length) this.#load(i);
	}

	/** Takes the item at `i` out of the queue. */
	remove(i: number) {
		const wasCurrent = i === this.index;
		const wasPlaying = this.playing;
		const next = removeAt(this.queue, this.index, i);
		if (!next.queue.length) return this.stop();
		this.queue = next.queue;
		if (wasCurrent) this.#load(next.index, wasPlaying);
		else {
			this.index = next.index;
			this.#save();
		}
	}

	/** Moves a queue item; the current track keeps playing. */
	move(from: number, to: number) {
		const next = moveItem(this.queue, this.index, from, to);
		this.queue = next.queue;
		this.index = next.index;
		this.#save();
	}

	/** Removes everything after the current track. */
	clearUpcoming() {
		if (!this.hasNext) return;
		const removed = this.#snapshot();
		this.queue = this.queue.slice(0, this.index + 1);
		this.#save();
		toast.show('Cleared the queue.', { label: 'Undo', run: () => this.#resume(removed, true) });
	}

	toggle() {
		const a = this.#audio;
		if (!a || !this.current) return;
		if (this.failed) return this.#load(this.index);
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
		const s = Math.max(0, Math.min(seconds, this.duration || seconds));
		if (this.#audio) this.#audio.currentTime = s;
		this.position = s;
		this.#positionState(true);
	}

	/** Closes the player; Undo brings the queue back where it was, paused. */
	close() {
		if (!this.current) return;
		const snap = this.#snapshot();
		this.stop();
		toast.show('Closed the player.', { label: 'Undo', run: () => this.#resume(snap, false) });
	}

	/** Empties the queue and forgets it (sign-out, or the end of a session). */
	stop() {
		const a = this.#audio;
		if (a) {
			a.pause();
			a.removeAttribute('src');
			a.load();
		}
		this.queue = [];
		this.index = -1;
		this.context = null;
		this.playing = false;
		this.position = 0;
		this.duration = 0;
		this.error = null;
		this.failed = false;
		this.#save();
		this.#mediaMetadata();
	}

	#load(i: number, autoplay = true) {
		this.index = i;
		this.error = null;
		this.failed = false;
		this.position = 0;
		const t = this.current;
		this.duration = (t?.length_ms ?? 0) / 1000;
		this.#save();
		this.#savePosition(true);
		this.#mediaMetadata();
		const a = this.#audio;
		if (!a || !t?.file_id) return;
		a.src = streamUrl(t.file_id);
		if (autoplay) this.#start();
		else this.playing = false;
	}

	#start() {
		this.#audio?.play().catch((e: unknown) => {
			if (!(e instanceof DOMException)) return;
			// A newer load() interrupts the previous play(); an undecodable source also
			// fires the element's error event, which skips it.
			if (e.name === 'AbortError' || e.name === 'NotSupportedError') return;
			this.playing = false;
			if (e.name === 'NotAllowedError') this.error = 'Press play to start.';
		});
	}

	/** The element could not play the current file: say why, and go on with the queue. */
	#fail(err: MediaError | null) {
		const t = this.current;
		this.playing = false;
		if (err?.code === MediaError.MEDIA_ERR_NETWORK) {
			this.error = 'Lost the connection to the server. Press play to try again.';
			this.failed = true;
			return;
		}
		const what = formatName(t) || 'this format';
		this.failed = true;
		if (this.hasNext) {
			toast.show(`Skipped ${quoted(t?.title)}: this browser can't play ${what}.`);
			this.#load(this.index + 1);
		} else {
			this.error = `This browser can't play ${what}.`;
		}
	}

	#nothingPlayable(tracks: readonly Track[]) {
		const withFile = tracks.filter((t) => t.file_id);
		toast.show(
			withFile.length
				? notPlayableReason(withFile.map((t) => formatName(t)))
				: 'None of these tracks are in the library.'
		);
	}

	#snapshot(): Snapshot {
		return {
			queue: [...this.queue],
			index: this.index,
			position: this.position,
			context: this.context
		};
	}

	#resume(s: Snapshot, keepPlaying: boolean) {
		const current = this.current;
		this.queue = s.queue;
		this.context = s.context;
		// Undoing "clear" while the same track plays only puts the rest back.
		if (keepPlaying && current && s.queue[s.index]?.track_id === current.track_id) {
			this.index = s.index;
			this.#save();
			return;
		}
		this.#resumeAt = s.position;
		this.#load(s.index, false);
		this.position = s.position;
		this.#savePosition(true);
	}

	// ---- Kept between visits ------------------------------------------------------------

	#save() {
		if (!this.#user || typeof localStorage === 'undefined') return;
		try {
			if (!this.queue.length) {
				localStorage.removeItem(QUEUE_KEY);
				localStorage.removeItem(POSITION_KEY);
				return;
			}
			let queue = this.queue;
			let index = this.index;
			if (queue.length > SAVED_MAX) {
				const from = Math.max(0, Math.min(index - 100, queue.length - SAVED_MAX));
				queue = queue.slice(from, from + SAVED_MAX);
				index -= from;
			}
			const saved: Saved = { v: 1, user: this.#user, queue, index, context: this.context };
			localStorage.setItem(QUEUE_KEY, JSON.stringify(saved));
		} catch {
			// Storage full or blocked: the queue just isn't kept.
		}
	}

	#savePosition(now = false) {
		if (!this.#user || !this.current) return;
		const t = Date.now();
		if (!now && t - this.#positionSavedAt < 5000) return;
		this.#positionSavedAt = t;
		try {
			localStorage.setItem(POSITION_KEY, String(Math.floor(this.position)));
		} catch {
			// As above.
		}
	}

	#restore() {
		if (this.current || !this.#user) return;
		let saved: Saved | null;
		try {
			saved = JSON.parse(localStorage.getItem(QUEUE_KEY) ?? 'null') as Saved | null;
		} catch {
			return;
		}
		if (!saved || saved.v !== 1 || saved.user !== this.#user || !saved.queue?.length) return;
		const position = Number(localStorage.getItem(POSITION_KEY)) || 0;
		this.queue = saved.queue;
		this.context = saved.context ?? null;
		this.#resumeAt = position;
		this.#load(Math.min(Math.max(saved.index, 0), saved.queue.length - 1), false);
		this.position = position;
		this.#savePosition(true);
	}

	// ---- Lock screen, headphones, car (Media Session, PB-006) -----------------------------

	#mediaHandlers() {
		if (!('mediaSession' in navigator)) return;
		const set = (action: MediaSessionAction, handler: MediaSessionActionHandler) => {
			try {
				navigator.mediaSession.setActionHandler(action, handler);
			} catch {
				// The browser does not support this action.
			}
		};
		set('play', () => {
			if (this.#audio?.paused) this.toggle();
		});
		set('pause', () => this.#audio?.pause());
		set('previoustrack', () => this.prev());
		set('nexttrack', () => this.next());
		set('seekto', (d) => {
			if (d.seekTime != null) this.seek(d.seekTime);
		});
		set('seekbackward', (d) => this.seek(this.position - (d.seekOffset ?? 10)));
		set('seekforward', (d) => this.seek(this.position + (d.seekOffset ?? 10)));
	}

	#mediaMetadata() {
		if (typeof navigator === 'undefined' || !('mediaSession' in navigator)) return;
		const t = this.current;
		if (!t || typeof MediaMetadata === 'undefined') {
			navigator.mediaSession.metadata = null;
			return;
		}
		const sizes = [128, 256, 512] as const;
		navigator.mediaSession.metadata = new MediaMetadata({
			title: t.title,
			artist: t.artist_credit ?? '',
			album: t.release_title,
			artwork: t.cover_image_id
				? sizes.map((s) => ({
						src: new URL(imageUrl(t.cover_image_id, s)!, location.href).href,
						sizes: `${s}x${s}`
					}))
				: []
		});
	}

	#playbackState() {
		if ('mediaSession' in navigator) {
			navigator.mediaSession.playbackState = this.playing ? 'playing' : 'paused';
		}
	}

	#positionState(now = false) {
		if (!('mediaSession' in navigator) || !navigator.mediaSession.setPositionState) return;
		const t = Date.now();
		if (!now && t - this.#positionStateAt < 1000) return;
		this.#positionStateAt = t;
		const duration = this.duration;
		if (!(duration > 0)) return;
		try {
			navigator.mediaSession.setPositionState({
				duration,
				position: Math.min(Math.max(this.position, 0), duration),
				playbackRate: 1
			});
		} catch {
			// Position past the end while a new track loads: the next update fixes it.
		}
	}
}

function capitalised(s: string) {
	return s.charAt(0).toUpperCase() + s.slice(1);
}

export const player = new Player();
