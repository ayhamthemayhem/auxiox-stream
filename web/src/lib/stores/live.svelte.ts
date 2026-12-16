// WebSocket client for server events (API-005): job progress, library changes and the
// self-updater. Reconnects with backoff; after a reconnect the server sends `hello`.
import type { Schemas } from '#lib/api/client.js';

export interface JobProgress {
	id: string;
	kind: string;
	status: string;
	phase?: string | null;
	done?: number | null;
	total?: number | null;
}

type ServerEvent =
	| { type: 'hello'; data: { version: string; user_id: string; update: Schemas['UpdateStatus'] } }
	| { type: 'job.progress'; data: JobProgress }
	| { type: 'library.changed'; data: Record<string, number> }
	| { type: 'server.update'; data: Schemas['UpdateStatus'] }
	| { type: 'resync'; data: null };

class Live {
	connected = $state(false);
	serverVersion = $state<string | null>(null);
	update = $state<Schemas['UpdateStatus'] | null>(null);
	/** Running and recently finished jobs by ID. */
	jobs = $state<Record<string, JobProgress>>({});
	/** Increments whenever library content changes; pages reload their data on change. */
	libraryVersion = $state(0);
	/** Set when the server came back with a different version (it updated itself). */
	serverRestarted = $state(false);

	#ws: WebSocket | null = null;
	#retry = 0;
	#timer: ReturnType<typeof setTimeout> | null = null;
	#stopped = true;

	start() {
		if (!this.#stopped) return;
		this.#stopped = false;
		this.#connect();
	}

	stop() {
		this.#stopped = true;
		if (this.#timer) clearTimeout(this.#timer);
		this.#ws?.close();
		this.#ws = null;
		this.connected = false;
	}

	get activeJobs(): JobProgress[] {
		return Object.values(this.jobs).filter((j) => j.status === 'running' || j.status === 'queued');
	}

	#connect() {
		const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
		const ws = new WebSocket(`${proto}//${location.host}/api/v1/ws`);
		this.#ws = ws;
		ws.onopen = () => {
			this.connected = true;
			this.#retry = 0;
		};
		ws.onmessage = (m) => {
			try {
				this.#handle(JSON.parse(m.data as string) as ServerEvent);
			} catch {
				// Ignore malformed messages.
			}
		};
		ws.onclose = () => {
			this.connected = false;
			this.#ws = null;
			if (this.#stopped) return;
			const delay = Math.min(30_000, 500 * 2 ** this.#retry++) * (0.75 + Math.random() / 2);
			this.#timer = setTimeout(() => this.#connect(), delay);
		};
	}

	#handle(ev: ServerEvent) {
		switch (ev.type) {
			case 'hello':
				if (this.serverVersion && this.serverVersion !== ev.data.version)
					this.serverRestarted = true;
				if (this.serverVersion !== null) this.libraryVersion++;
				this.serverVersion = ev.data.version;
				this.update = ev.data.update;
				break;
			case 'job.progress': {
				this.jobs[ev.data.id] = ev.data;
				if (ev.data.status === 'done' || ev.data.status === 'failed') {
					const id = ev.data.id;
					setTimeout(() => delete this.jobs[id], 8000);
				}
				break;
			}
			case 'library.changed':
				this.libraryVersion++;
				break;
			case 'server.update':
				this.update = ev.data;
				break;
			case 'resync':
				this.libraryVersion++;
				break;
		}
	}
}

export const live = new Live();
