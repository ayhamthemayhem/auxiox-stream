<script lang="ts">
	// A playlist: its sleeve, name and spec line; Play, Shuffle and Order for mixing; then its
	// entries, which the owner (and everyone, when shared as editable) can drag or move with
	// the arrow keys, and take out again. Entries no longer in the library keep their place,
	// greyed, with the text they had when they were added.
	import Missing from '#lib/components/Missing.svelte';
	import PageLoading from '#lib/components/PageLoading.svelte';
	import { loadError, type LoadError } from '#lib/load-error.js';
	import PlayButton from '#lib/components/PlayButton.svelte';
	import BackLink from '#lib/components/BackLink.svelte';
	import PageTitle from '#lib/components/PageTitle.svelte';
	import { tick } from 'svelte';
	import { MediaQuery } from 'svelte/reactivity';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { ApiError, api, call, type Schemas } from '#lib/api/client.js';
	import Icon from '#lib/components/Icon.svelte';
	import KeyCell from '#lib/components/KeyCell.svelte';
	import Menu from '#lib/components/Menu.svelte';
	import PlaylistCover from '#lib/components/PlaylistCover.svelte';
	import Playing from '#lib/components/Playing.svelte';
	import SelectionBar from '#lib/components/SelectionBar.svelte';
	import Sheet from '#lib/components/Sheet.svelte';
	import TrackMenu from '#lib/components/TrackMenu.svelte';
	import {
		count,
		duration,
		listBpm,
		formatLine,
		longDuration,
		mixLine,
		relativeTime
	} from '#lib/format.js';
	import { harmonicOrder, mixCost, transitionNote, type MixPoint } from '#lib/harmonic.js';
	import type { MenuItem } from '#lib/menu.js';
	import { canPlayTrack } from '#lib/playable.js';
	import { entryTracks, playlistSpec } from '#lib/playlists.js';
	import { Selection } from '#lib/selection.svelte.js';
	import { keyMove, sortable } from '#lib/sortable.js';
	import { live } from '#lib/stores/live.svelte.js';
	import { player } from '#lib/stores/player.svelte.js';
	import { picker, playlists } from '#lib/stores/playlists.svelte.js';
	import { toast } from '#lib/stores/toast.svelte.js';

	type Entry = Schemas['PlaylistEntry'];
	type Sharing = Schemas['PlaylistSharing'];

	let p = $state<Schemas['PlaylistDetail'] | null>(null);
	let error = $state<LoadError | null>(null);
	let announce = $state('');
	let list: HTMLOListElement | undefined = $state();

	let editing = $state(false);
	let sharingOpen = $state(false);
	let deleting = $state(false);
	let form = $state({ name: '', description: '' });
	let formError = $state<string | null>(null);
	let saving = $state(false);

	const id = $derived(page.params.id ?? '');

	$effect(() => {
		void live.libraryVersion;
		void load(id);
	});

	async function load(pid: string) {
		try {
			p = await call(api.GET('/api/v1/playlists/{id}', { params: { path: { id: pid } } }));
			error = null;
		} catch (e) {
			p = null;
			error = loadError(e);
		}
	}

	/** Takes the server's summary after a change (counts, covers, duration). */
	function apply(s: Schemas['PlaylistSummary']) {
		if (p && s.id === p.id) p = { ...p, ...s, items: p.items };
	}

	const items = $derived(p?.items ?? []);
	const queue = $derived(entryTracks(items));
	const context = $derived(p ? { label: p.name, href: `/playlists/${p.id}` } : null);
	const canPlay = $derived(queue.some((t) => canPlayTrack(t)));
	const canEdit = $derived(!!p?.can_edit);
	const hasMix = $derived(items.some((e) => e.track?.file?.key || e.track?.file?.tempo));
	/** The Format column only when the files differ; when they all agree, one badge says it. */
	const formats = $derived([
		...new Set(items.flatMap((e) => (e.track?.file ? [formatLine(e.track.file)] : [])))
	]);
	const hasFmt = $derived(formats.length > 1);
	const mixable = $derived(
		items.filter((e) => e.track?.file?.key || e.track?.file?.tempo).length >= 3
	);

	// Transitions: the step from each track to the next, in words between the rows. On after
	// Order for mixing, so the new order explains itself; remembered on this device.
	const STEPS_KEY = 'auxiox.playlist.transitions';
	let steps = $state(
		typeof localStorage !== 'undefined' && localStorage.getItem(STEPS_KEY) === '1'
	);
	function setSteps(on: boolean) {
		steps = on;
		try {
			localStorage.setItem(STEPS_KEY, on ? '1' : '0');
		} catch {
			// Private windows may refuse; the choice still holds for this visit.
		}
	}
	const notes = $derived(
		items.map((e, i) => (i ? transitionNote(point(items[i - 1]), point(e)) : null))
	);

	// Select: entries to play, add or take out together.
	const sel = new Selection();
	const order = $derived(items.map((e) => e.item_id));
	const chosen = $derived(entryTracks(items.filter((e) => sel.has(e.item_id))));

	const SHARING: { value: Sharing; label: string; hint: string; icon: 'lock' | 'users' }[] = [
		{ value: 'private', label: 'Private', hint: 'Only you see it.', icon: 'lock' },
		{
			value: 'read',
			label: 'Shared, read-only',
			hint: 'Everyone on this server can find and play it.',
			icon: 'users'
		},
		{
			value: 'edit',
			label: 'Shared, editable',
			hint: 'Everyone can also add, take out and reorder tracks. Only you can rename, share or delete it.',
			icon: 'users'
		}
	];
	const sharingLabel = $derived(SHARING.find((s) => s.value === p?.sharing)?.label ?? '');

	function message(e: unknown) {
		return e instanceof Error ? e.message : String(e);
	}

	function playFrom(i: number) {
		const t = items[i]?.track;
		if (!t || !context) return;
		const start = queue.indexOf(t);
		if (player.isCurrent(t.track_id) && player.context?.href === context.href) player.toggle();
		else player.play(queue, start, context);
	}

	/** The row last clicked: marked, so a double click is seen to be next. */
	let marked = $state<number | null>(null);

	/** A tap on a touch screen or a double click plays (or, while selecting, a click picks);
	 *  clicks on links and buttons are theirs. */
	function rowPlay(e: MouseEvent, i: number, playable: boolean) {
		if ((e.target as Element).closest('a, button, input, label, select, [popover]')) return;
		if (sel.on) {
			if (e.type === 'click') sel.pick(order, i, e.shiftKey);
			return;
		}
		if (!playable) return;
		if (e.type === 'dblclick' || matchMedia('(pointer: coarse)').matches) playFrom(i);
		else marked = i;
	}

	// Changes to the order go out one at a time, each with the order as it is then.
	let chain: Promise<unknown> = Promise.resolve();

	function sendOrder(ids: string[], undo?: string[]) {
		const pid = p?.id;
		if (!pid) return;
		chain = chain.then(async () => {
			try {
				apply(await playlists.reorder(pid, ids));
				if (undo)
					toast.show('Put in mixing order', {
						label: 'Undo',
						run: () => setOrder(undo)
					});
			} catch (e) {
				await load(pid);
				toast.show(
					e instanceof ApiError && e.status === 409
						? 'Someone changed this playlist meanwhile. Here it is as it is now.'
						: `Couldn't save the new order: ${message(e)}`
				);
			}
		});
	}

	/** Puts the entries in the given order (by entry ID) here at once, then on the server. */
	function setOrder(ids: string[], undo?: string[]) {
		if (!p) return;
		const byId = new Map(p.items.map((e) => [e.item_id, e]));
		const next = ids.flatMap((i) => byId.get(i) ?? []);
		if (next.length !== p.items.length) return;
		p.items = next.map((e, position) => ({ ...e, position }));
		sendOrder(ids, undo);
	}

	async function move(from: number, to: number, focus = false) {
		if (!p) return;
		const next = [...p.items];
		const [e] = next.splice(from, 1);
		next.splice(to, 0, e);
		setOrder(next.map((x) => x.item_id));
		announce = `Moved ${e.title} to position ${to + 1} of ${next.length}.`;
		if (!focus) return;
		await tick();
		list?.querySelector<HTMLElement>(`[data-index="${to}"] [data-handle]`)?.focus();
	}

	function onhandlekey(e: KeyboardEvent, i: number) {
		const to = keyMove(e, i, items.length);
		if (to !== null) void move(i, to, true);
	}

	async function remove(i: number) {
		if (!p) return;
		const pid = p.id;
		const name = p.name;
		const e = p.items[i];
		p.items = p.items.filter((_, j) => j !== i).map((x, position) => ({ ...x, position }));
		announce = `Took ${e.title} out of the playlist.`;
		try {
			await chain;
			apply(await playlists.remove(pid, [e.item_id]));
			const t = e.track;
			toast.show(
				`Took “${e.title}” out of “${name}”`,
				t
					? {
							label: 'Undo',
							run: () =>
								void playlists
									.add(pid, [{ track_id: t.track_id, file_id: t.file_id, item_id: e.item_id }], {
										allowDuplicates: true,
										position: i
									})
									.then(() => load(pid))
									.catch((err: unknown) => toast.show(`Couldn't put it back: ${message(err)}`))
						}
					: undefined
			);
		} catch (err) {
			await load(pid);
			toast.show(`Couldn't take it out: ${message(err)}`);
		}
	}

	/** Takes the picked entries out together; Undo puts back the ones still in the library. */
	async function removeChosen() {
		if (!p) return;
		const pid = p.id;
		const name = p.name;
		const gone = p.items.flatMap((e, i) => (sel.has(e.item_id) ? [{ e, i }] : []));
		if (!gone.length) return;
		const n = count(gone.length, 'track');
		p.items = p.items.filter((e) => !sel.has(e.item_id)).map((x, position) => ({ ...x, position }));
		sel.clear();
		announce = `Took ${n} out of the playlist.`;
		try {
			await chain;
			apply(
				await playlists.remove(
					pid,
					gone.map(({ e }) => e.item_id)
				)
			);
			const back = gone.filter(({ e }) => e.track && !e.missing);
			toast.show(
				`Took ${n} out of “${name}”`,
				back.length ? { label: 'Undo', run: () => void putBack(pid, back) } : undefined
			);
		} catch (err) {
			await load(pid);
			toast.show(`Couldn't take them out: ${message(err)}`);
		}
	}

	/** Back where they were, the earliest first so each lands in its old place. */
	async function putBack(pid: string, back: { e: Entry; i: number }[]) {
		try {
			for (const { e, i } of back) {
				const t = e.track!;
				await playlists.add(
					pid,
					[{ track_id: t.track_id, file_id: t.file_id, item_id: e.item_id }],
					{ allowDuplicates: true, position: i }
				);
			}
		} catch (err) {
			toast.show(`Couldn't put them all back: ${message(err)}`);
		}
		await load(pid);
	}

	function point(e: Entry): MixPoint | null {
		const f = e.track?.file;
		return f ? { key: f.key?.camelot, bpm: f.tempo?.bpm } : null;
	}

	/** Order for mixing: neighbours on the Camelot wheel, small tempo steps (harmonic.ts). */
	function orderForMixing() {
		if (!p) return;
		const before = p.items.map((e) => e.item_id);
		const next = harmonicOrder(p.items, point);
		if (mixCost(next.map(point)) >= mixCost(p.items.map(point)) - 1e-9) {
			toast.show('This order already mixes as smoothly as any.');
			return;
		}
		setOrder(
			next.map((e) => e.item_id),
			before
		);
		setSteps(true);
	}

	function startEdit() {
		if (!p) return;
		form = { name: p.name, description: p.description ?? '' };
		formError = null;
		editing = true;
	}

	async function saveEdit(e: SubmitEvent) {
		e.preventDefault();
		if (!p) return;
		saving = true;
		formError = null;
		try {
			apply(
				await playlists.update(p.id, {
					name: form.name.trim(),
					description: form.description.trim()
				})
			);
			editing = false;
		} catch (err) {
			formError = message(err);
		} finally {
			saving = false;
		}
	}

	async function share(value: Sharing) {
		if (!p || p.sharing === value) return;
		const was = p.sharing;
		p.sharing = value;
		try {
			apply(await playlists.update(p.id, { sharing: value }));
		} catch (err) {
			if (p) p.sharing = was;
			toast.show(`Couldn't change who sees it: ${message(err)}`);
		}
	}

	async function remove_playlist() {
		if (!p) return;
		saving = true;
		try {
			await playlists.delete(p.id);
			deleting = false;
			toast.show(`Deleted “${p.name}”`);
			void goto('/playlists');
		} catch (err) {
			toast.show(`Couldn't delete it: ${message(err)}`);
		} finally {
			saving = false;
		}
	}

	/** Phones keep the hero to Play, Shuffle and ⋯: the rest goes in the menu. */
	const phone = new MediaQuery('max-width: 760px');

	const menu = $derived<(MenuItem | null)[]>(
		p
			? [
					{
						label: 'Play next',
						icon: 'playNext',
						run: () => player.playNext(queue),
						disabled: !canPlay
					},
					{
						label: 'Add to queue',
						icon: 'queue',
						run: () => player.addToQueue(queue),
						disabled: !canPlay
					},
					{
						label: 'Add to another playlist…',
						icon: 'playlistAdd',
						run: () => picker.open(queue, p?.name ?? ''),
						disabled: !queue.length
					},
					...(phone.current && canEdit && mixable
						? [{ label: 'Order for mixing', icon: 'sparkle' as const, run: orderForMixing }]
						: []),
					...(p.is_owner
						? [
								null,
								{ label: 'Rename and describe…', icon: 'edit' as const, run: startEdit },
								{
									label: 'Who can see it…',
									icon: 'users' as const,
									run: () => (sharingOpen = true)
								},
								{ label: 'Delete playlist…', icon: 'trash' as const, run: () => (deleting = true) }
							]
						: [])
				]
			: []
	);

	function rowMenu(e: Entry, i: number): MenuItem[] {
		return canEdit
			? [{ label: 'Take out of this playlist', icon: 'x', run: () => void remove(i) }]
			: [];
	}
</script>

<PageTitle value={p?.name ?? 'Playlist'} />

<div class="page">
	<BackLink href="/playlists" label="Playlists" />

	{#if error}
		<Missing
			{error}
			what="playlist"
			gone="It was deleted, or it isn’t shared with you."
			list={{ href: '/playlists', label: 'Playlists' }}
			onretry={() => void load(id)}
		/>
	{:else if p}
		<header class="head">
			<div class="art"><PlaylistCover ids={p.cover_image_ids} title={p.name} size={512} /></div>
			<div class="info">
				<p class="kind small">
					<Icon name={p.sharing === 'private' ? 'lock' : 'users'} size={14} />
					{#if p.is_owner}
						{p.sharing === 'private' ? 'Private playlist' : `Playlist · ${sharingLabel}`}
					{:else}
						{p.owner.display_name}’s playlist{p.sharing === 'edit' ? ' · you can edit it' : ''}
					{/if}
				</p>
				<h1>{p.name}</h1>
				{#if p.description}<p class="desc muted">{p.description}</p>{/if}
				<div class="meta">
					<p class="spec tabular">
						{playlistSpec(p, count, longDuration)} · changed {relativeTime(p.updated_at)}
					</p>
					{#if formats.length === 1}<span class="badge accent">{formats[0]}</span>{/if}
				</div>
				<div class="actions">
					<PlayButton
						href={context?.href}
						onplay={() => player.play(queue, 0, context)}
						disabled={!canPlay}
					/>
					<button class="btn" onclick={() => player.shuffle(queue, context)} disabled={!canPlay}>
						<Icon name="shuffle" size={18} /> Shuffle
					</button>
					{#if canEdit && mixable}
						<button
							class="btn hero-extra"
							onclick={orderForMixing}
							title="Puts keys that mix next to each other (neighbours on the Camelot wheel) with small tempo steps. Undo from the message that follows."
						>
							<Icon name="sparkle" size={18} /> Order for mixing
						</button>
					{/if}
					<Menu items={menu} label="More for the playlist {p.name}" title={p.name} />
				</div>
			</div>
		</header>

		<section class="entries" aria-label="Tracks">
			{#if !items.length}
				<div class="empty">
					<p>Nothing in it yet.</p>
					<p class="small muted">
						Choose <strong>Add to playlist</strong> in a track’s ⋯ menu, on an album, or in the
						player. <a class="link" href="/tracks">Browse tracks</a>
					</p>
				</div>
			{:else}
				<div class="listbar">
					{#if hasMix && items.length > 1}
						<label class="check small">
							<input
								type="checkbox"
								checked={steps}
								onchange={(ev) => setSteps(ev.currentTarget.checked)}
							/>
							<span>Show transitions</span>
						</label>
					{/if}
					<button class="btn ghost" aria-pressed={sel.on} onclick={() => sel.toggle()}>
						{sel.on ? 'Done' : 'Select'}
					</button>
				</div>
				<div
					class="cols small"
					class:edit={canEdit}
					class:nomix={!hasMix}
					class:nofmt={!hasFmt}
					aria-hidden="true"
				>
					{#if canEdit}<span></span>{/if}<span class="c-no">#</span><span>Title</span><span
						class="album"
					>
						Album
					</span>{#if hasMix}<span class="mix">Key</span><span class="mix bpm">
							BPM
						</span>{/if}{#if hasFmt}<span class="fmt"> Format </span>{/if}<span class="len">
						Time
					</span><span></span>
				</div>
				<ol
					class="tracklist"
					bind:this={list}
					use:sortable={{ onmove: (from, to) => void move(from, to) }}
				>
					{#each items as e, i (e.item_id)}
						{@const t = e.track}
						{@const playing = !!t && player.isCurrent(t.track_id)}
						{@const playable = !!t && canPlayTrack(t)}
						{@const note = steps ? notes[i] : null}
						<li
							data-index={i}
							class:missing={e.missing}
							class:playing
							class:marked={marked === i && !sel.on}
							class:chosen={sel.has(e.item_id)}
						>
							{#if note}
								<p class="step small" class:edit={canEdit} class:rough={note.rough}>
									<span class="sr-only">From the track before:</span>
									<Icon name="arrowDown" size={12} />
									{note.text}
								</p>
							{/if}
							<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
							<div
								class="row"
								class:edit={canEdit}
								class:nomix={!hasMix}
								class:nofmt={!hasFmt}
								class:can-play={playable}
								class:picking={sel.on}
								onclick={(ev) => rowPlay(ev, i, playable)}
								ondblclick={(ev) => rowPlay(ev, i, playable)}
							>
								{#if canEdit}
									<button
										class="handle"
										data-handle
										aria-label="Move {e.title}: use the arrow keys"
										onkeydown={(ev) => onhandlekey(ev, i)}
									>
										<Icon name="grip" size={18} stroke={2.6} />
									</button>
								{/if}
								{#if sel.on}
									<label class="no tick">
										<input
											type="checkbox"
											checked={sel.has(e.item_id)}
											onclick={(ev) => sel.pick(order, i, ev.shiftKey)}
										/>
										<span class="sr-only">Select {e.title}</span>
									</label>
								{:else if playable}
									<button
										class="no tabular"
										onclick={() => playFrom(i)}
										aria-label={playing && player.playing ? `Pause ${e.title}` : `Play ${e.title}`}
									>
										<span class="num">
											{#if playing}<Playing />{:else}{i + 1}{/if}
										</span>
										<span class="icon">
											<Icon
												name={playing && player.playing ? 'pauseSolid' : 'playSolid'}
												size={14}
											/>
										</span>
									</button>
								{:else}
									<span class="no tabular"><span class="num">{i + 1}</span></span>
								{/if}
								<span class="title">
									<span class="name">{e.title}</span>
									{#if e.artist_credit}<span class="small muted line">{e.artist_credit}</span>{/if}
									{#if e.missing}
										<span class="small faint">Not in the library any more</span>
									{:else if t && !playable}
										<span class="small faint">
											{formatLine(t.file)} · can't play in this browser
										</span>
									{:else if t && mixLine(t.file)}
										<span class="small muted phone-only tabular">{mixLine(t.file)}</span>
									{/if}
								</span>
								<span class="album small muted">
									{#if t}<a
											class="link"
											href="/albums/{t.album_id}?edition={t.release_id}#track-{t.track_id}"
										>
											{t.release_title}
										</a>{/if}
								</span>
								{#if hasMix}
									<span class="mix key muted"><KeyCell file={t?.file} /></span>
									<span class="mix bpm tabular muted">{listBpm(t?.file?.tempo?.bpm)}</span>
								{/if}
								{#if hasFmt}
									<span class="fmt small faint">{t?.file ? formatLine(t.file) : ''}</span>
								{/if}
								<span class="len tabular muted">{duration(t?.length_ms ?? e.length_ms)}</span>
								{#if t}
									<TrackMenu tracks={[t]} label={e.title} extra={rowMenu(e, i)} />
								{:else if canEdit}
									<Menu items={rowMenu(e, i)} label="More for {e.title}" title={e.title} />
								{:else}
									<span></span>
								{/if}
							</div>
						</li>
					{/each}
				</ol>
				<p class="sr-only" role="status">{announce}</p>
				<SelectionBar selection={sel} tracks={chosen}>
					{#snippet extra()}
						{#if canEdit}
							<button class="btn" onclick={() => void removeChosen()}>
								<Icon name="x" size={18} /> Take out
							</button>
						{/if}
					{/snippet}
				</SelectionBar>
			{/if}
		</section>
	{:else}
		<PageLoading label="Loading the playlist" />
	{/if}
</div>

<Sheet bind:open={editing} label="Rename and describe">
	<form class="form" onsubmit={saveEdit}>
		<label class="field">
			Name
			<input class="input" maxlength="200" required autocomplete="off" bind:value={form.name} />
		</label>
		<label class="field">
			Description
			<textarea class="input" rows="3" maxlength="2000" bind:value={form.description}></textarea>
		</label>
		{#if formError}<p class="error small" role="alert">{formError}</p>{/if}
		<div class="form-actions">
			<button type="button" class="btn ghost" onclick={() => (editing = false)}>Cancel</button>
			<button class="btn primary" disabled={!form.name.trim() || saving}>Save</button>
		</div>
	</form>
</Sheet>

<Sheet bind:open={sharingOpen} label="Who can see it">
	{#if p}
		<fieldset class="sharing">
			<legend class="sr-only">Who can see {p.name}</legend>
			{#each SHARING as s (s.value)}
				<label class="choice" class:on={p.sharing === s.value}>
					<input
						type="radio"
						name="sharing"
						value={s.value}
						checked={p.sharing === s.value}
						onchange={() => share(s.value)}
					/>
					<Icon name={s.icon} size={18} />
					<span>
						<span class="c-label">{s.label}</span>
						<span class="small muted">{s.hint}</span>
					</span>
					<span class="tick" aria-hidden="true">
						{#if p.sharing === s.value}<Icon name="check" size={18} />{/if}
					</span>
				</label>
			{/each}
		</fieldset>
	{/if}
</Sheet>

<Sheet bind:open={deleting} label="Delete this playlist?">
	{#if p}
		<p>
			“{p.name}” goes for good{p.sharing !== 'private' ? ', for everyone it is shared with' : ''}.
			The tracks stay in the library.
		</p>
		<div class="form-actions">
			<button class="btn ghost" onclick={() => (deleting = false)}>Keep it</button>
			<button class="btn danger" disabled={saving} onclick={remove_playlist}>
				Delete playlist
			</button>
		</div>
	{/if}
</Sheet>

<style>
	.head {
		display: grid;
		grid-template-columns: minmax(180px, 260px) 1fr;
		gap: 2rem;
		align-items: end;
	}
	.kind {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		margin: 0 0 0.4rem;
		color: var(--fg-muted);
		font-weight: 600;
	}
	h1 {
		font-size: clamp(2.25rem, 5vw, 5rem);
		line-height: 1.02;
		letter-spacing: -0.015em;
		overflow-wrap: anywhere;
	}
	.desc {
		margin: 0.6rem 0 0;
		max-width: 40rem;
		white-space: pre-line;
	}
	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 0.9rem;
		align-items: center;
		margin-top: 0.8rem;
	}
	.head .meta .spec {
		margin: 0;
	}
	.head .spec {
		margin: 0.8rem 0 0;
	}
	.actions {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		flex-wrap: wrap;
		margin-top: 1rem;
	}
	.entries {
		margin-top: 2.25rem;
	}
	.empty {
		padding: 1.5rem 0;
		border-top: 1px solid var(--border);
	}
	.empty p {
		margin: 0 0 0.35rem;
	}

	.tracklist {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	/* View and select controls for the list, on the line above its column heads. */
	.listbar {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		gap: 0.5rem 1.25rem;
		margin-bottom: 0.5rem;
	}
	.check {
		display: inline-flex;
		align-items: center;
		gap: 0.45rem;
		color: var(--fg-muted);
		cursor: pointer;
	}
	/* The step from the track before, set at the title's edge: words, then the row. */
	.step {
		display: flex;
		align-items: center;
		gap: 0.35rem;
		margin: 0;
		padding: 0.4rem 0.5rem 0 3.75rem;
		color: var(--fg-faint);
	}
	.step.edit {
		padding-left: 6.5rem;
	}
	.step.rough {
		color: var(--fg-muted);
		font-weight: 600;
	}
	/* While selecting, the number's place holds the checkbox (.no sets the cell). */
	.tick input {
		width: 18px;
		height: 18px;
		margin: 0;
	}
	.row.picking {
		cursor: pointer;
	}
	.tracklist li.chosen {
		background: var(--bg-elev);
		box-shadow: inset 2px 0 0 var(--fg);
	}
	.tracklist li {
		border-bottom: 1px solid var(--border);
		background: var(--bg);
		transition: transform 0.15s;
	}
	.tracklist li:hover {
		background: var(--bg-hover);
	}
	.tracklist li:global(.dragging) {
		position: relative;
		z-index: 1;
		transition: none;
		background: var(--bg-lift);
		box-shadow: var(--shadow);
	}
	.cols,
	.row {
		display: grid;
		grid-template-columns:
			2.5rem minmax(0, 1fr) minmax(0, 0.6fr) 2.5rem 3rem 11.5rem 3.5rem
			auto;
		gap: 0.75rem;
		align-items: center;
	}
	.cols.nomix,
	.row.nomix {
		grid-template-columns: 2.5rem minmax(0, 1fr) minmax(0, 0.6fr) 11.5rem 3.5rem auto;
	}
	.cols.edit,
	.row.edit {
		grid-template-columns:
			2rem 2.5rem minmax(0, 1fr) minmax(0, 0.6fr) 2.5rem 3rem 11.5rem 3.5rem
			auto;
	}
	.cols.edit.nomix,
	.row.edit.nomix {
		grid-template-columns: 2rem 2.5rem minmax(0, 1fr) minmax(0, 0.6fr) 11.5rem 3.5rem auto;
	}
	/* Every file the same: no Format column (the hero's badge says it once). */
	@media (min-width: 1101px) {
		.cols.nofmt,
		.row.nofmt {
			grid-template-columns: 2.5rem minmax(0, 1fr) minmax(0, 0.6fr) 2.5rem 3rem 3.5rem auto;
		}
		.cols.nomix.nofmt,
		.row.nomix.nofmt {
			grid-template-columns: 2.5rem minmax(0, 1fr) minmax(0, 0.6fr) 3.5rem auto;
		}
		.cols.edit.nofmt,
		.row.edit.nofmt {
			grid-template-columns: 2rem 2.5rem minmax(0, 1fr) minmax(0, 0.6fr) 2.5rem 3rem 3.5rem auto;
		}
		.cols.edit.nomix.nofmt,
		.row.edit.nomix.nofmt {
			grid-template-columns: 2rem 2.5rem minmax(0, 1fr) minmax(0, 0.6fr) 3.5rem auto;
		}
	}
	.cols {
		padding: 0 0.5rem 0.45rem;
		border-bottom: 1px solid var(--border);
		color: var(--fg-muted);
		font-weight: 600;
		font-size: 0.78rem;
	}
	.cols .c-no,
	.bpm,
	.len {
		text-align: right;
	}
	.row {
		padding: 0.5rem;
	}
	.row.can-play {
		cursor: default;
	}
	.tracklist li.playing {
		background: var(--bg-elev);
	}
	.tracklist li.playing .name {
		color: var(--accent-ink);
	}
	.tracklist li.missing .name,
	.tracklist li.missing .no,
	.tracklist li.missing .len {
		color: var(--fg-faint);
	}
	.handle {
		display: grid;
		place-items: center;
		width: 2rem;
		height: 2.2rem;
		border: 0;
		background: transparent;
		color: var(--fg-faint);
		cursor: grab;
		touch-action: none;
	}
	.handle:hover {
		color: var(--fg);
	}
	.no {
		display: grid;
		place-items: center end;
		border: 0;
		background: none;
		padding: 0;
		color: var(--fg-muted);
		cursor: pointer;
		height: 1.8rem;
	}
	.no > * {
		grid-area: 1 / 1;
	}
	.no .icon {
		display: none;
		color: var(--accent-ink);
	}
	/* Hovering anywhere on a row turns its number into the play glyph. */
	.row:hover button.no .num,
	button.no:focus-visible .num {
		visibility: hidden;
	}
	.row:hover button.no .icon,
	button.no:focus-visible .icon {
		display: grid;
	}
	li.marked {
		background: var(--bg-lift);
	}
	.title {
		display: grid;
		min-width: 0;
	}
	.name,
	.line,
	.album,
	.fmt {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.name {
		font-weight: 550;
	}
	.phone-only {
		display: none;
	}

	.form {
		display: grid;
		gap: 0.9rem;
	}
	textarea.input {
		resize: vertical;
		min-height: 5rem;
	}
	.form-actions {
		display: flex;
		justify-content: flex-end;
		gap: 0.5rem;
		margin-top: 0.5rem;
	}
	.sharing {
		border: 0;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.5rem;
	}
	/* A choice is the whole card: lifted ink and a ✓ when chosen, no box inside to read as a
	   half-ticked checkbox. The radio stays for keyboards and screen readers. */
	.choice {
		position: relative;
		display: grid;
		grid-template-columns: auto 1fr 18px;
		gap: 0.75rem;
		align-items: start;
		padding: 0.75rem 0.85rem;
		border: 1px solid var(--border);
		border-radius: var(--r-md);
		cursor: pointer;
	}
	.choice:hover {
		border-color: var(--fg-faint);
	}
	.choice.on {
		border-color: var(--fg-muted);
		background: var(--bg-lift);
	}
	.choice input {
		position: absolute;
		opacity: 0;
		width: 1px;
		height: 1px;
		margin: 0;
		pointer-events: none;
	}
	.choice:has(:focus-visible) {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	.tick {
		display: grid;
	}
	.choice > span {
		display: grid;
		gap: 0.15rem;
	}
	.c-label {
		font-weight: 650;
	}

	@media (max-width: 1100px) {
		.cols,
		.row,
		.cols.nomix,
		.row.nomix {
			grid-template-columns: 2.5rem minmax(0, 1fr) 2.5rem 3rem 3.5rem auto;
		}
		.cols.nomix,
		.row.nomix {
			grid-template-columns: 2.5rem minmax(0, 1fr) 3.5rem auto;
		}
		.cols.edit,
		.row.edit {
			grid-template-columns: 2rem 2.5rem minmax(0, 1fr) 2.5rem 3rem 3.5rem auto;
		}
		.cols.edit.nomix,
		.row.edit.nomix {
			grid-template-columns: 2rem 2.5rem minmax(0, 1fr) 3.5rem auto;
		}
		.album,
		.fmt {
			display: none;
		}
	}
	@media (pointer: coarse) {
		.row {
			min-height: 52px;
			padding-block: 0.25rem;
		}
		.row.can-play {
			cursor: pointer;
		}
		.handle {
			height: 44px;
		}
	}
	/* Phones: handle, number, title (with key and tempo under it), time, menu. */
	@media (max-width: 760px) {
		.head {
			grid-template-columns: 1fr;
			gap: 1.25rem;
		}
		.art {
			width: min(64vw, 260px);
		}
		.actions {
			flex-wrap: nowrap;
		}
		.actions .hero-extra {
			display: none;
		}
		.actions .btn {
			min-height: 44px;
		}
		.cols,
		.row,
		.cols.nomix,
		.row.nomix {
			grid-template-columns: 2rem minmax(0, 1fr) 3rem auto;
			gap: 0.5rem;
		}
		.cols.edit,
		.row.edit,
		.cols.edit.nomix,
		.row.edit.nomix {
			grid-template-columns: 2rem 2rem minmax(0, 1fr) 3rem auto;
			gap: 0.5rem;
		}
		.mix {
			display: none;
		}
		.phone-only {
			display: block;
		}
		.step {
			padding-left: 3rem;
		}
		.step.edit {
			padding-left: 5.5rem;
		}
		.listbar .btn {
			min-height: 44px;
		}
	}

	/* The header's last cell stands in for the ⋯ button, so the columns line up. */
	.cols > :last-child {
		width: 2rem;
	}
	@media (pointer: coarse) {
		.cols > :last-child {
			width: 44px;
		}
	}
</style>
