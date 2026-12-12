<script lang="ts">
	// Everyone's prompts, which are public. Between heats, what each seat changed.
	import type { MatchView, SeatId } from '../api/types.ts';
	import { promptChanges, promptsFor, seatName } from '../live/model.ts';
	import EntrySummary from './EntrySummary.svelte';

	let { match, mySeatId = null }: { match: MatchView; mySeatId?: SeatId | null } = $props();

	const prompts = $derived([...promptsFor(match.entries, match.stage)]);
	const changes = $derived(promptChanges(match.entries, match.stage));
	const showChanges = $derived(match.stage > 0 && changes.length > 0);
	let view = $state<'prompts' | 'changes'>('prompts');
	const uid = $props.id();
</script>

<section aria-labelledby="{uid}-h">
	<div class="spread">
		<h3 id="{uid}-h">Everyone’s prompts</h3>
		{#if showChanges}
			<div class="row" role="group" aria-label="Show">
				<button class="small" aria-pressed={view === 'prompts'} onclick={() => (view = 'prompts')}>Current</button>
				<button class="small" aria-pressed={view === 'changes'} onclick={() => (view = 'changes')}>Changes since {match.stage_label} {match.stage}</button>
			</div>
		{/if}
	</div>
	<p class="tiny muted">Prompts are public from the moment they are submitted. A prompt identical to one posted earlier by another seat earns no points.</p>

	{#if prompts.length === 0}
		<p class="muted small">Nobody has submitted a prompt yet.</p>
	{:else if view === 'prompts' || !showChanges}
		<ul class="list">
			{#each prompts as [seatId, entry] (seatId)}
				<li class={{ mine: seatId === mySeatId }}>
					<div><strong>{seatName(match, seatId)}</strong>{#if seatId === mySeatId}{' '}<span class="tag info">you</span>{/if}</div>
					<EntrySummary {entry} {match} />
				</li>
			{/each}
		</ul>
	{:else}
		<ul class="list">
			{#each changes as change (change.seatId)}
				<li class={{ mine: change.seatId === mySeatId }}>
					<div class="spread">
						<strong>{seatName(match, change.seatId)}</strong>
						{#if !change.before}<span class="tag info">new this {match.stage_label.toLowerCase()}</span>
						{:else if !change.changed}<span class="tag">unchanged</span>
						{:else}<span class="tag warn">rewritten</span>{/if}
					</div>
					{#if change.changed}
						<pre class="diff" aria-label="Line changes: removed lines start with minus, added lines with plus">{#each change.lines as line, i (i)}<span class={line.op}>{line.op === 'added' ? '+ ' : line.op === 'removed' ? '− ' : '  '}{line.text}</span>{/each}</pre>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}
</section>

<style>
	.list {
		list-style: none;
		margin: 0.5rem 0 0;
		padding: 0;
		display: grid;
		gap: 0.75rem;
	}
	.list li {
		display: grid;
		gap: 0.3rem;
		padding-left: 0.6rem;
		border-left: 3px solid var(--border);
	}
	.list li.mine {
		border-left-color: var(--info);
	}
	.diff {
		font-size: 0.82rem;
		background: var(--surface-2);
		border-radius: var(--radius-sm);
		padding: 0.4rem 0;
		overflow-x: auto;
	}
	.diff span {
		display: block;
		padding: 0 0.55rem;
	}
	.diff .added {
		background: var(--added-bg);
	}
	.diff .removed {
		background: var(--removed-bg);
		text-decoration: line-through;
		text-decoration-color: color-mix(in srgb, var(--bad) 60%, transparent);
	}
	button[aria-pressed='true'] {
		border-color: var(--accent);
		color: var(--accent);
	}
</style>
