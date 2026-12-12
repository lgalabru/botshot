<script lang="ts">
	import type { Entry, MatchView } from '../api/types.ts';
	import { ago, bytes, shortHash } from '../format.ts';
	import { seatName } from '../live/model.ts';

	let { entry, match, showText = true }: { entry: Entry | null; match: MatchView; showText?: boolean } = $props();
</script>

{#if !entry}
	<span class="muted">No entry</span>
{:else if entry.kind === 'prompt'}
	<div class="entry">
		<div class="row tiny">
			<span class="muted num">{entry.bytes} bytes · {match.stage_label} {entry.stage + 1}</span>
			{#if entry.locked}<span class="tag">locked</span>{/if}
			{#if entry.carried}<span class="tag info">carried over</span>{/if}
			{#if entry.duplicate_of}<span class="tag warn">same as {seatName(match, entry.duplicate_of)}: no points</span>{/if}
			<span class="muted">{ago(entry.submitted_at)}</span>
		</div>
		{#if showText}<pre class="text">{entry.text}</pre>{/if}
	</div>
{:else if entry.kind === 'model'}
	<div class="entry">
		<div><strong>{entry.filename}</strong> <span class="muted small num">{bytes(entry.bytes)}</span></div>
		<div class="tiny muted">SHA-256 <code title={entry.digest}>{shortHash(entry.digest, 16)}</code></div>
		<div class="row tiny">
			{#if entry.qualification.status === 'passed'}<span class="tag good">qualified</span>
			{:else if entry.qualification.status === 'failed'}<span class="tag bad">failed qualification</span>
			{:else}<span class="tag warn">checking</span>{/if}
			{#if entry.locked}<span class="tag">locked</span>{/if}
		</div>
		{#if entry.qualification.detail}<div class="tiny muted">{entry.qualification.detail}</div>{/if}
	</div>
{:else if entry.kind === 'module'}
	<div class="entry">
		<div><strong>{entry.house_id ? `Built-in: ${entry.house_id}` : entry.summary}</strong></div>
		{#if entry.locked}<span class="tag">locked</span>{/if}
	</div>
{:else}
	<div class="entry">
		<div><strong>Built-in trader: {entry.label}</strong></div>
		{#if entry.locked}<span class="tag">locked</span>{/if}
	</div>
{/if}

<style>
	.entry {
		display: grid;
		gap: 0.25rem;
		min-width: 0;
	}
	.text {
		font-size: 0.82rem;
		background: var(--surface-2);
		border-radius: var(--radius-sm);
		padding: 0.4rem 0.55rem;
		max-height: 12rem;
		overflow: auto;
	}
</style>
