import { api, call, setCsrfToken, type Schemas } from '#lib/api/client.js';

class Session {
	me = $state<Schemas['Me'] | null>(null);
	status = $state<Schemas['AuthStatus'] | null>(null);
	loaded = $state(false);

	get isAdmin() {
		return this.me?.role === 'admin';
	}

	/** Loads setup state and the current user (null when signed out). */
	async load() {
		this.status = await call(api.GET('/api/v1/auth/status'));
		if (this.status.user) {
			try {
				this.setMe(await call(api.GET('/api/v1/auth/me')));
			} catch {
				this.setMe(null);
			}
		} else {
			this.setMe(null);
		}
		this.loaded = true;
	}

	setMe(me: Schemas['Me'] | null) {
		this.me = me;
		setCsrfToken(me?.csrf_token ?? null);
	}

	async login(username: string, password: string) {
		await call(api.POST('/api/v1/auth/login', { body: { username, password } }));
		await this.load();
	}

	async setup(username: string, password: string, display_name?: string) {
		await call(api.POST('/api/v1/auth/setup', { body: { username, password, display_name } }));
		await this.load();
	}

	async logout() {
		try {
			await call(api.POST('/api/v1/auth/logout'));
		} finally {
			this.setMe(null);
			if (this.status) this.status = { ...this.status, user: null };
		}
	}
}

export const session = new Session();
