<script lang="ts">
	import { live } from '#lib/stores/live.svelte.js';

	const NAMES: Record<string, string> = {
		'library.scan': 'Scanning library',
		'library.analyze': 'Analysing audio'
	};
	const PHASES: Record<string, string> = {
		discovering: 'looking for files',
		analyzing: 'loudness and fingerprints'
	};
</script>

{#each live.activeJobs as job (job.id)}
	{@const pct = job.total ? Math.min(100, Math.round(((job.done ?? 0) / job.total) * 100)) : null}
	<div class="job" role="status">
		<div class="row small">
			<span class="name">{NAMES[job.kind] ?? job.kind}</span>
			<span class="muted">
				{#if job.phase}{PHASES[job.phase] ?? job.phase}{/if}
				{#if job.total}· {(job.done ?? 0).toLocaleString()} / {job.total.toLocaleString()}{/if}
			</span>
		</div>
		<div class="bar" class:indeterminate={pct === null}>
			<div class="fill" style:width={pct === null ? '30%' : pct + '%'}></div>
		</div>
	</div>
{/each}

<style>
	.job {
		display: grid;
		gap: 0.35rem;
		padding: 0.6rem 0;
	}
	.row {
		display: flex;
		justify-content: space-between;
		gap: 0.75rem;
	}
	.name {
		font-weight: 650;
	}
	.bar {
		height: 4px;
		border-radius: 4px;
		background: var(--bg-sunken);
		overflow: hidden;
	}
	.fill {
		height: 100%;
		background: var(--accent);
		border-radius: 4px;
		transition: width 0.4s;
	}
	.indeterminate .fill {
		animation: slide 1.2s ease-in-out infinite;
	}
	@keyframes slide {
		from {
			transform: translateX(-100%);
		}
		to {
			transform: translateX(340%);
		}
	}
</style>
