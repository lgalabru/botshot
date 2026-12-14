<script lang="ts">
	// A seat's own view under the stage: its brief and options as the agent reads them, its stack
	// and record, its last call (on time, late, invalid or failed, and how long it took) and what
	// it has used of the model.
	import type { DocEvent, MatchView, ModuleEntry } from '../../api/types.ts';
	import SeatBadge from '../../show/SeatBadge.svelte';
	import type { Agent, LcPublic, SeatMine } from './types.ts';
	import { chips, stakeWords } from './view.ts';

	let { mine, match, agent, pub, events }: { mine: SeatMine; match: MatchView; agent: Agent | null; pub: LcPublic; events: DocEvent[] } = $props();

	const entry = $derived(match.entries.filter((e) => e.seat_id === mine.seat_id && e.kind === 'module').at(-1) as ModuleEntry | undefined);
	const options = $derived(Object.entries((entry?.options ?? {}) as Record<string, unknown>));
	const lastStatus: Record<string, string> = { ok: 'on time', late: 'late: it staked nothing and lost the blind', invalid: 'invalid: it staked nothing and lost the blind', failed: 'failed: it staked nothing and lost the blind' };
	const outEvent = $derived(events.findLast((e) => e.kind === 'eliminated' && e.seat_id === mine.seat_id));
</script>

<section class="dock" aria-label="Your seat">
	<header>
		<SeatBadge seatId={mine.seat_id} name={agent?.name ?? mine.seat_id} size={26} out={agent?.status === 'out'} you />
		{#if agent}
			<dl>
				<div><dt>Stack</dt><dd class="num gold">{chips(agent.stack)}</dd></div>
				<div><dt>Right</dt><dd class="num">{agent.stats.right}</dd></div>
				<div><dt>Wrong</dt><dd class="num">{agent.stats.wrong}</dd></div>
				<div><dt>Missed</dt><dd class="num">{agent.stats.dead}</dd></div>
			</dl>
		{/if}
	</header>
	{#if outEvent}<p class="out">{outEvent.text}</p>{/if}

	<div class="grid">
		<div class="block">
			<h4>Your brief</h4>
			{#if entry?.house_id}
				<p>House agent: {entry.summary}</p>
			{:else if entry?.text}
				<blockquote>{entry.text}</blockquote>
			{:else}
				<p class="muted">{entry?.summary ?? 'No entry.'}</p>
			{/if}
			{#if options.length}
				<p class="opts">
					{#each options as [k, v] (k)}<span class="tag">{k} {String(v)}</span>{/each}
				</p>
			{/if}
		</div>
		<div class="block">
			<h4>Its last call</h4>
			{#if mine.last_call}
				<p><b class={mine.last_call.status === 'ok' ? 'good' : 'bad'}>{lastStatus[mine.last_call.status]}</b> · {(mine.last_call.latency_ms / 1000).toFixed(1)} s</p>
				{#if mine.last_call.error}<p class="small bad">{mine.last_call.error}</p>{/if}
			{:else}
				<p class="muted">No call yet: it is asked when betting opens.</p>
			{/if}
			{#if agent?.stakes && (pub.clock.phase !== 'betting' && pub.clock.phase !== 'deal')}
				<p class="small">This hand: <b>{stakeWords(agent.stakes)}</b>{#if agent.reason}{' · '}<i>{agent.reason}</i>{/if}</p>
			{/if}
		</div>
		<div class="block">
			<h4>Model use</h4>
			<p class="num">{chips(mine.usage.calls)} calls · {chips(mine.usage.tokens)} tokens{#if mine.usage.cost_usd != null}{' · '}${mine.usage.cost_usd.toFixed(4)}{/if}</p>
		</div>
	</div>
</section>

<style>
	.dock {
		display: grid;
		gap: 0.7rem;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.6rem 1.2rem;
	}
	dl {
		display: flex;
		gap: 1.2rem;
		margin: 0;
	}
	dt {
		font-size: 0.66rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-weight: 800;
		font-size: 1.15rem;
	}
	.gold {
		color: var(--gold);
	}
	.out {
		margin: 0;
		color: var(--bad);
		font-weight: 700;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1.6fr) minmax(0, 1fr) minmax(0, 0.8fr);
		gap: 0.8rem;
	}
	.block {
		padding: 0.7rem 0.85rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	h4 {
		margin: 0 0 0.4rem;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	blockquote {
		margin: 0;
		padding-left: 0.7rem;
		border-left: 3px solid #b9862f;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	p {
		margin: 0.2rem 0 0;
	}
	.opts {
		display: flex;
		gap: 0.3rem;
		flex-wrap: wrap;
		margin-top: 0.5rem;
	}
	.good {
		color: var(--good);
	}
	.bad {
		color: var(--bad);
	}
	@media (max-width: 900px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
