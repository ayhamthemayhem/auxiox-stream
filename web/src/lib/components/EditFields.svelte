<script lang="ts">
	// "Edit fields" on the album page (§6.7 section 9): overrides that survive refreshes
	// (DM-001), for this user or for everyone, each with a revert.
	import { api, call, type Schemas } from '#lib/api/client.js';
	import { capitalize } from '#lib/format.js';
	import Icon from './Icon.svelte';

	let {
		album,
		release,
		onchange
	}: {
		album: Schemas['AlbumDetail'];
		release: Schemas['ReleaseDetail'];
		onchange: () => void;
	} = $props();

	interface Field {
		key: string;
		entity_type: 'release_group' | 'release';
		entity_id: string;
		field: string;
		label: string;
		value: string;
	}

	const fields = $derived<Field[]>([
		...(
			[
				['title', 'Album title', album.title],
				['first_release_date', 'Original release date', album.first_release_date],
				['primary_type', 'Album type', album.primary_type]
			] as const
		).map(([field, label, value]) => ({
			key: `release_group.${field}`,
			entity_type: 'release_group' as const,
			entity_id: album.id,
			field,
			label,
			value: value ?? ''
		})),
		...(
			[
				['title', 'Edition title', release.title],
				['disambiguation', 'Edition name', release.disambiguation],
				['date', 'Edition date', release.date],
				['country', 'Country', release.country],
				['barcode', 'Barcode', release.barcode],
				['packaging', 'Packaging', release.packaging],
				['status', 'Status', release.status]
			] as const
		).map(([field, label, value]) => ({
			key: `release.${field}`,
			entity_type: 'release' as const,
			entity_id: release.id,
			field,
			label,
			value: value ?? ''
		}))
	]);

	let selected = $state('release_group.title');
	const current = $derived(fields.find((f) => f.key === selected) ?? fields[0]);
	// A new field starts from its current value.
	let value = $derived(current.value);
	let global = $state(false);
	let busy = $state(false);
	let error = $state<string | null>(null);

	const overrides = $derived([...album.overrides, ...release.overrides]);
	const tracks = $derived(release.media.flatMap((m) => m.tracks));

	function overrideLabel(o: Schemas['OverrideInfo']) {
		if (o.entity_type === 'track') {
			const t = tracks.find((x) => x.id === o.entity_id);
			return `Track ${t?.number ?? ''} ${o.field}`.replace(/\s+/g, ' ');
		}
		return (
			fields.find((f) => f.entity_type === o.entity_type && f.field === o.field)?.label ??
			capitalize(`${o.entity_type.replace('_', ' ')} ${o.field.replace('_', ' ')}`)
		);
	}

	async function save(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = null;
		try {
			await call(
				api.PUT('/api/v1/library/overrides', {
					body: {
						entity_type: current.entity_type,
						entity_id: current.entity_id,
						field: current.field,
						value: value.trim(),
						global
					}
				})
			);
			onchange();
		} catch (err) {
			error = String((err as Error).message ?? err);
		} finally {
			busy = false;
		}
	}

	async function revert(o: Schemas['OverrideInfo']) {
		busy = true;
		error = null;
		try {
			await call(
				api.DELETE('/api/v1/library/overrides', {
					params: {
						query: {
							entity_type: o.entity_type,
							entity_id: o.entity_id,
							field: o.field,
							global: o.scope === 'global'
						}
					}
				})
			);
			onchange();
		} catch (err) {
			error = String((err as Error).message ?? err);
		} finally {
			busy = false;
		}
	}
</script>

<form class="edit" onsubmit={save}>
	<label class="field">
		Field
		<select class="input" bind:value={selected}>
			{#each fields as f (f.key)}<option value={f.key}>{f.label}</option>{/each}
		</select>
	</label>
	<label class="field grow">
		New value
		<input class="input" bind:value required maxlength="1000" />
	</label>
	<fieldset class="scope">
		<legend class="sr-only">Who sees the change</legend>
		<label><input type="radio" bind:group={global} value={false} /> Just me</label>
		<label><input type="radio" bind:group={global} value={true} /> Everyone</label>
	</fieldset>
	<button class="btn primary" type="submit" disabled={busy || !value.trim()}>
		<Icon name="check" size={16} /> Save
	</button>
</form>
{#if error}<p class="error" role="alert">{error}</p>{/if}

{#if overrides.length}
	<h3 class="small muted">Edited fields</h3>
	<ul class="ovs">
		{#each overrides as o (o.entity_type + o.entity_id + o.field + o.scope)}
			<li>
				<span><strong>{overrideLabel(o)}</strong>: {o.value}</span>
				<span class="badge">{o.scope === 'global' ? 'everyone' : 'just you'}</span>
				<button
					class="btn ghost small"
					onclick={() => revert(o)}
					disabled={busy}
					aria-label="Revert {overrideLabel(o)}"
				>
					Revert
				</button>
			</li>
		{/each}
	</ul>
{/if}

<style>
	.edit {
		display: flex;
		flex-wrap: wrap;
		align-items: end;
		gap: 0.75rem;
	}
	.field select {
		width: auto;
	}
	.grow {
		flex: 1;
		min-width: 200px;
	}
	.scope {
		display: flex;
		gap: 0.75rem;
		border: 0;
		padding: 0 0 0.55rem;
		margin: 0;
		font-size: 0.9rem;
	}
	.scope label {
		display: inline-flex;
		gap: 0.3rem;
		align-items: center;
	}
	h3 {
		margin: 1rem 0 0.4rem;
		font-size: 0.8rem;
		text-transform: uppercase;
		letter-spacing: 0.05em;
	}
	.ovs {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.25rem;
	}
	.ovs li {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		flex-wrap: wrap;
		font-size: 0.92rem;
	}
</style>
