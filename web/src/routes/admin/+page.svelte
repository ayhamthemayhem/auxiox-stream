<script lang="ts">
	import { jobName, jobResult, jobStatus } from '#lib/jobs.js';
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { api, call, type Schemas } from '#lib/api/client.js';
	import Icon from '#lib/components/Icon.svelte';
	import JobProgress from '#lib/components/JobProgress.svelte';
	import { relativeTime, shortPath } from '#lib/format.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { session } from '#lib/stores/session.svelte.js';
	import { ask } from '#lib/stores/confirm.svelte.js';

	let library = $state<Schemas['LibrarySettings'] | null>(null);
	let jobs = $state<Schemas['Job'][]>([]);
	let users = $state<Schemas['User'][]>([]);
	let neverSplit = $state<string[]>([]);
	let update = $state<Schemas['UpdateStatus'] | null>(null);
	let busy = $state<string | null>(null);
	let message = $state<string | null>(null);
	const failed = $derived(library?.analysis_failures.reduce((n, f) => n + f.files, 0) ?? 0);
	/** The formats a failure's files are in, from their extensions: "DSF, DFF". */
	function formats(paths: string[]) {
		const exts = paths
			.map((p) => /\.([a-z0-9]{2,5})$/i.exec(p)?.[1]?.toUpperCase())
			.filter((x): x is string => !!x);
		return [...new Set(exts)].join(', ');
	}

	let newUser = $state({ username: '', password: '', display_name: '', role: 'member' });
	let newName = $state('');

	$effect(() => {
		if (session.isAdmin) void loadAll();
	});

	// Live: the job list reloads when a job starts or finishes (not on every progress tick).
	const jobStates = $derived(
		Object.values(live.jobs)
			.map((j) => `${j.id}:${j.status}`)
			.join()
	);
	$effect(() => {
		void jobStates;
		if (!session.isAdmin) return;
		void loadJobs();
		// A finished scan or analysis changes ffmpeg's status and the failures.
		void loadLibrary();
	});
	$effect(() => {
		if (live.update) update = live.update;
	});

	async function loadAll() {
		[library, users, neverSplit, update] = await Promise.all([
			call(api.GET('/api/v1/admin/library')),
			call(api.GET('/api/v1/users')),
			call(api.GET('/api/v1/admin/never-split')),
			call(api.GET('/api/v1/admin/update'))
		]);
		await loadJobs();
	}

	async function loadLibrary() {
		library = await call(api.GET('/api/v1/admin/library'));
	}

	/** Finished runs that did the same thing in a row fold into one row: "Nothing new · 12 runs". */
	const jobRows = $derived.by(() => {
		const rows: { job: Schemas['Job']; summary: string; runs: number }[] = [];
		for (const job of jobs) {
			const summary = job.status === 'done' ? jobResult(job.kind, job.result) : '';
			const last = rows.at(-1);
			const quiet = job.status === 'done' || job.status === 'cancelled';
			if (
				quiet &&
				last &&
				last.job.kind === job.kind &&
				last.job.status === job.status &&
				last.summary === summary
			)
				last.runs++;
			else rows.push({ job, summary, runs: 1 });
		}
		return rows;
	});

	async function loadJobs() {
		jobs = await call(api.GET('/api/v1/jobs', { params: { query: { limit: 25 } } }));
	}

	async function run(label: string, f: () => Promise<unknown>) {
		busy = label;
		message = null;
		try {
			await f();
		} catch (e) {
			message = String((e as Error).message ?? e);
		} finally {
			busy = null;
		}
	}

	const scan = (force: boolean) =>
		run(force ? 'force' : 'scan', async () => {
			await call(api.POST('/api/v1/admin/scans', { body: { force } }));
			await loadJobs();
		});

	const checkUpdate = () =>
		run('check', async () => {
			update = await call(api.POST('/api/v1/admin/update/check'));
		});

	const installUpdate = () =>
		run('install', async () => {
			const go = await ask({
				title: `Install Auxiox ${update?.latest_version}?`,
				body: 'The server restarts to finish, so playback stops for everyone for a moment. Settings, users and the library stay as they are.',
				confirm: 'Install and restart'
			});
			if (!go) return;
			update = await call(api.POST('/api/v1/admin/update/install'));
		});

	const cancelJob = (id: string) =>
		run('cancel', async () => {
			await call(api.POST('/api/v1/jobs/{id}/cancel', { params: { path: { id } } }));
			await loadJobs();
		});

	const addUser = (e: SubmitEvent) => {
		e.preventDefault();
		return run('user', async () => {
			await call(
				api.POST('/api/v1/users', {
					body: { ...newUser, display_name: newUser.display_name || undefined }
				})
			);
			newUser = { username: '', password: '', display_name: '', role: 'member' };
			users = await call(api.GET('/api/v1/users'));
		});
	};

	const setRole = (u: Schemas['User'], role: string) =>
		run('role', async () => {
			await call(
				api.PATCH('/api/v1/users/{id}', { params: { path: { id: u.id } }, body: { role } })
			);
			users = await call(api.GET('/api/v1/users'));
		});

	const deleteUser = (u: Schemas['User']) =>
		run('delete', async () => {
			const go = await ask({
				title: `Delete ${u.username}?`,
				body: 'Their playlists go too, also the ones they share, along with their own corrections, and every device they use is signed out. The library stays as it is. This can’t be undone.',
				confirm: 'Delete user',
				danger: true
			});
			if (!go) return;
			await call(api.DELETE('/api/v1/users/{id}', { params: { path: { id: u.id } } }));
			users = await call(api.GET('/api/v1/users'));
		});

	const addName = (e: SubmitEvent) => {
		e.preventDefault();
		const name = newName.trim();
		if (!name) return;
		return run('name', async () => {
			await call(api.POST('/api/v1/admin/never-split', { body: { name } }));
			newName = '';
			neverSplit = await call(api.GET('/api/v1/admin/never-split'));
		});
	};

	const removeName = (name: string) =>
		run('name', async () => {
			await call(api.DELETE('/api/v1/admin/never-split', { body: { name } }));
			neverSplit = await call(api.GET('/api/v1/admin/never-split'));
		});

	const STATUS_CLASS: Record<string, string> = {
		done: 'ok',
		failed: 'bad',
		running: 'accent',
		queued: ''
	};
	const UPDATE_STATE: Record<string, string> = {
		idle: 'Not checked yet',
		checking: 'Checking…',
		available: 'Update available',
		up_to_date: 'Up to date',
		downloading: 'Downloading…',
		installed: 'Installed, restarting…',
		error: 'Last check failed',
		disabled: 'Off'
	};
</script>

<PageTitle value="Administration" />

{#if session.loaded && !session.isAdmin}
	<div class="page narrow">
		<div class="page-head">
			<div>
				<h1>Administration</h1>
				<p class="spec">For the admins of this server</p>
			</div>
		</div>
		<div class="card">
			<h2>Only admins can open Administration</h2>
			<p class="muted">Ask an admin of this server to add a library folder, a user or an update.</p>
			<a class="btn" href="/">Go to Home</a>
		</div>
	</div>
{:else}
	<div class="page narrow">
		<div class="page-head">
			<div>
				<h1>Administration</h1>
				<p class="spec">
					{[
						update ? `Version ${update.current_version}` : '',
						users.length ? `${users.length} ${users.length === 1 ? 'user' : 'users'}` : '',
						library
							? `${library.paths.length} library ${library.paths.length === 1 ? 'folder' : 'folders'}`
							: ''
					]
						.filter(Boolean)
						.join(' · ')}
				</p>
			</div>
			<nav class="subnav" aria-label="Administration pages">
				<a class="btn" href="/admin/metadata"><Icon name="sources" size={18} /> Metadata sources</a>
				<a class="btn" href="/review"><Icon name="review" size={18} /> Review matches</a>
			</nav>
		</div>
		{#if message}<p class="error" role="alert">{message}</p>{/if}

		<!-- Updates -->
		<section class="section first">
			<h2>Updates</h2>
			{#if update}
				<div class="card">
					<div class="row">
						<div>
							<div class="strong">
								Auxiox {update.current_version}
								<span class="badge" class:accent={update.update_available}>
									{UPDATE_STATE[update.state] ?? update.state}
								</span>
							</div>
							<div class="small muted">
								{#if update.enabled}
									Releases from <code>{update.repo}</code> · checked {relativeTime(
										update.last_checked_at
									)}
									· {update.auto_install ? 'installs automatically' : 'asks before installing'}
								{:else}
									{update.error}
								{/if}
							</div>
						</div>
						{#if update.enabled}
							<div class="actions">
								<button
									class="btn"
									onclick={checkUpdate}
									disabled={!!busy || update.state === 'checking'}
								>
									<Icon name="refresh" size={18} /> Check now
								</button>
								{#if update.update_available && !update.restart_pending}
									<button class="btn primary" onclick={installUpdate} disabled={!!busy}>
										<Icon name="download" size={18} /> Install {update.latest_version}
									</button>
								{/if}
							</div>
						{/if}
					</div>
					{#if update.enabled && update.error}<p class="error small">{update.error}</p>{/if}
					{#if update.update_available && update.release_notes}
						<details>
							<summary class="small">What's new in {update.latest_version}</summary>
							<pre class="notes">{update.release_notes}</pre>
						</details>
					{/if}
				</div>
			{/if}
		</section>

		<!-- Library -->
		<section class="section">
			<h2>Library</h2>
			{#if library}
				<div class="card">
					<div class="row">
						<div>
							{#if library.paths.length}
								{#each library.paths as p (p)}<div><code>{p}</code></div>{/each}
							{:else}
								<div class="strong">No library folders configured</div>
							{/if}
							<div class="small muted">
								Last full scan {relativeTime(library.last_scan_at)} · file watching {library.watch
									? 'on'
									: 'off'}
								{#if library.config_path}· set in <code>{library.config_path}</code>{/if}
							</div>
							{#if library.ffmpeg?.version}
								<div class="small muted">
									ffmpeg {library.ffmpeg.version} · <code>{library.ffmpeg.path}</code>
								</div>
							{/if}
						</div>
						<div class="actions">
							<button class="btn" onclick={() => scan(false)} disabled={!!busy}>
								<Icon name="refresh" size={18} /> Rescan
							</button>
							<button class="btn ghost" onclick={() => scan(true)} disabled={!!busy}>
								Full rescan
							</button>
						</div>
					</div>
					<p class="small muted">
						Rescan picks up files added, changed or removed since the last scan. A full rescan reads
						every file again, for tags edited without changing the file’s date.
					</p>
					{#if !library.paths.length}
						<p class="small muted">
							Set <code>library.paths</code> in the config file (or
							<code>AUXIOX_LIBRARY__PATHS</code>) and restart the server.
						</p>
					{/if}
					{#if library.ffmpeg && !library.ffmpeg.version}
						<div class="notice small" role="status">
							<div class="error">
								ffmpeg is not available: <code>{library.ffmpeg.path}</code>
								{library.ffmpeg.error ?? 'did not run'}.
							</div>
							<div class="muted">
								Opus, DSD, WavPack, APE and Musepack files can't be analysed until it is. Install
								ffmpeg, or set <code>transcode.ffmpeg_path</code> to its full path, then rescan.
							</div>
						</div>
					{/if}
					{#if failed}
						<div class="notice small">
							<div class="strong">
								{failed === 1 ? '1 file' : `${failed.toLocaleString()} files`} could not be analysed
							</div>
							<ul class="failures">
								{#each library.analysis_failures as f (f.error)}
									<li>
										<details>
											<summary>
												<span class="tabular">{f.files.toLocaleString()}</span>
												{formats(f.paths) || 'Audio'}
												{f.files === 1 ? 'file' : 'files'} the decoder couldn’t read
											</summary>
											<p class="raw">The decoder said: <code>{f.error}</code></p>
											<ul class="paths">
												{#each f.paths as path (path)}<li title={path}>{shortPath(path)}</li>{/each}
												{#if f.files > f.paths.length}
													<li class="faint">
														and {(f.files - f.paths.length).toLocaleString()} more
													</li>
												{/if}
											</ul>
										</details>
									</li>
								{/each}
							</ul>
							<div class="muted">
								They're tried again once a day, and at the next scan after ffmpeg or the server
								changes.
							</div>
						</div>
					{/if}
					<JobProgress />
				</div>
			{/if}
		</section>

		<!-- Jobs -->
		<section class="section">
			<h2>Jobs</h2>
			<div class="card tight">
				<table class="list">
					<thead><tr><th>Job</th><th>Status</th><th>When</th><th></th></tr></thead>
					<tbody>
						{#each jobRows as { job: j, summary, runs } (j.id)}
							<tr>
								<td>
									<div>{jobName(j.kind)}</div>
									{#if summary || runs > 1}
										<div class="small muted">
											{[summary, runs > 1 ? `${runs} runs` : ''].filter(Boolean).join(' · ')}
										</div>
									{/if}
									{#if j.error}<div class="small error">{j.error}</div>{/if}
									{#if j.progress_message && j.status === 'running'}
										<div class="small muted">
											{j.progress_message}
											{j.progress_done ?? ''}{j.progress_total ? ` / ${j.progress_total}` : ''}
										</div>
									{/if}
								</td>
								<td>
									<span class="badge {STATUS_CLASS[j.status] ?? ''}">{jobStatus(j.status)}</span>
								</td>
								<td class="small muted">
									{relativeTime(j.finished_at ?? j.started_at ?? j.created_at)}
								</td>
								<td>
									{#if j.status === 'queued'}
										<button class="btn ghost small" onclick={() => cancelJob(j.id)}>Cancel</button>
									{/if}
								</td>
							</tr>
						{:else}
							<tr><td colspan="4" class="muted">No jobs yet.</td></tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>

		<!-- Users -->
		<section class="section">
			<h2>Users</h2>
			<div class="card tight">
				<table class="list">
					<thead><tr><th>User</th><th>Role</th><th></th></tr></thead>
					<tbody>
						{#each users as u (u.id)}
							<tr>
								<td>
									<div class="strong">{u.display_name}</div>
									<div class="small muted">{u.username}</div>
								</td>
								<td>
									{#if u.id === session.me?.id}
										<span class="you">{u.role === 'admin' ? 'Admin' : 'Member'} (you)</span>
									{:else}
										<select
											class="input role"
											aria-label="Role for {u.display_name}"
											value={u.role}
											onchange={(e) => setRole(u, e.currentTarget.value)}
										>
											<option value="member">Member</option>
											<option value="admin">Admin</option>
										</select>
									{/if}
								</td>
								<td class="right">
									{#if u.id !== session.me?.id}
										<button
											class="btn ghost danger"
											onclick={() => deleteUser(u)}
											aria-label="Delete {u.username}"
										>
											<Icon name="trash" size={18} />
										</button>
									{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
				<form class="inline add" onsubmit={addUser}>
					<label class="field">
						Username
						<input
							class="input"
							bind:value={newUser.username}
							required
							autocapitalize="none"
							autocomplete="off"
						/>
					</label>
					<label class="field">
						<span>Display name <span class="faint">(optional)</span></span>
						<input class="input" bind:value={newUser.display_name} autocomplete="off" />
					</label>
					<label class="field">
						<span>Password <span class="faint">(8+ characters)</span></span>
						<input
							class="input"
							type="password"
							bind:value={newUser.password}
							minlength="8"
							required
							autocomplete="new-password"
						/>
					</label>
					<label class="field">
						Role
						<select class="input" bind:value={newUser.role}>
							<option value="member">Member</option>
							<option value="admin">Admin</option>
						</select>
					</label>
					<button class="btn primary" type="submit" disabled={!!busy}>
						<Icon name="plus" size={18} /> Add user
					</button>
				</form>
			</div>
		</section>

		<!-- Never split -->
		<section class="section">
			<h2>Artist names that are never split</h2>
			<p class="small muted">
				Names like “AC/DC” or “Earth, Wind & Fire” contain separators but are one artist. Changes
				apply at the next full rescan.
			</p>
			<div class="card">
				<div class="chips">
					{#each neverSplit as n (n)}
						<span class="chip">
							{n}<button onclick={() => removeName(n)} aria-label="Remove {n}">
								<Icon name="x" size={14} />
							</button>
						</span>
					{/each}
				</div>
				<form class="inline two" onsubmit={addName}>
					<input
						class="input"
						placeholder="Artist name"
						aria-label="Artist name to keep whole"
						bind:value={newName}
					/>
					<button class="btn" type="submit" disabled={!!busy}>
						<Icon name="plus" size={18} /> Add
					</button>
				</form>
			</div>
		</section>
	</div>
{/if}

<style>
	.narrow {
		max-width: 900px;
	}
	.subnav {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
	}
	.first {
		margin-top: 0;
	}
	.strong {
		font-weight: 650;
		display: flex;
		align-items: center;
		gap: 0.5rem;
		flex-wrap: wrap;
	}
	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		flex-wrap: wrap;
	}
	.actions {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
	}
	code {
		background: var(--bg-sunken);
		padding: 0.1rem 0.35rem;
		border-radius: var(--r-xs);
		overflow-wrap: anywhere;
	}
	.tight {
		padding: 0.25rem 0.75rem 0.75rem;
	}
	.notice {
		display: grid;
		gap: 0.35rem;
		margin-top: 1rem;
		padding-top: 0.9rem;
		border-top: 1px solid var(--border);
	}
	.failures {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.25rem;
	}
	.failures summary {
		cursor: pointer;
	}
	.raw {
		margin: 0.35rem 0 0 3.1rem;
		color: var(--fg-muted);
		overflow-wrap: anywhere;
	}
	.paths {
		list-style: none;
		margin: 0.35rem 0 0.5rem 3.1rem;
		padding: 0;
		display: grid;
		gap: 0.15rem;
		font-family: var(--mono);
		font-size: 0.75rem;
		overflow-wrap: anywhere;
	}
	.failures .tabular {
		display: inline-block;
		margin-right: 0.4rem;
		min-width: 2.5rem;
		text-align: right;
		color: var(--fg-muted);
	}
	.badge.ok {
		color: var(--ok);
	}
	.badge.bad {
		color: var(--danger);
	}
	.right {
		text-align: right;
	}
	.role {
		width: auto;
		padding: 0.3rem 0.5rem;
	}
	.you {
		padding-left: 0.5rem;
	}
	.inline {
		display: grid;
		grid-template-columns: 1fr 1fr 1fr auto auto;
		gap: 0.5rem;
		margin-top: 0.9rem;
	}
	.inline.two {
		grid-template-columns: 1fr auto;
	}
	/* Labelled fields sit on one baseline with the button. */
	.inline.add {
		align-items: end;
	}
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 0.2rem;
		padding: 0.25rem 0.3rem 0.25rem 0.7rem;
		border-radius: var(--r-full);
		background: var(--bg-sunken);
		font-size: 0.85rem;
	}
	.chip button {
		display: grid;
		place-items: center;
		width: 28px;
		height: 28px;
		border: 0;
		background: transparent;
		color: var(--fg-muted);
		cursor: pointer;
		padding: 0;
		border-radius: 50%;
	}
	@media (pointer: coarse) {
		.chip button {
			width: 44px;
			height: 44px;
		}
	}
	.chip button:hover {
		background: var(--bg-hover);
		color: var(--fg);
	}
	details {
		margin-top: 0.75rem;
	}
	summary {
		cursor: pointer;
		font-weight: 600;
	}
	.notes {
		white-space: pre-wrap;
		font-family: var(--font);
		font-size: 0.85rem;
		color: var(--fg-muted);
		max-height: 300px;
		overflow: auto;
	}
	@media (max-width: 760px) {
		.inline {
			grid-template-columns: 1fr 1fr;
		}
	}
</style>
