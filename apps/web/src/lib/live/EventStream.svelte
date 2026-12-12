<script lang="ts">
	import type { LiveEvent, LiveEventKind, MatchView, SeatId } from '../api/types.ts';
	import { timeOfDay } from '../format.ts';
	import { seatName } from './model.ts';

	let {
		events,
		match,
		seatId = null,
		limit = 80
	}: { events: LiveEvent[]; match: MatchView | null; seatId?: SeatId | null; limit?: number } = $props();

	type Filter = 'all' | 'decisions' | 'notable';
	let filter = $state<Filter>('all');
	const uid = $props.id();

	const KIND: Record<LiveEventKind, string> = {
		segment_started: 'Start',
		segment_ended: 'End',
		decision: 'Decision',
		rejected: 'Refused',
		late: 'Late',
		knockout: 'Knockout',
		stop_out: 'Stop-out',
		arena_failed: 'Failed',
		ruling: 'Ruling'
	};
	const TONE: Partial<Record<LiveEventKind, string>> = {
		rejected: 'warn',
		late: 'warn',
		knockout: 'bad',
		stop_out: 'bad',
		arena_failed: 'bad',
		ruling: 'info',
		segment_started: 'info',
		segment_ended: 'info'
	};

	const shown = $derived.by(() => {
		const out: LiveEvent[] = [];
		for (let i = events.length - 1; i >= 0 && out.length < limit; i--) {
			const e = events[i];
			if (seatId && e.seat_id && e.seat_id !== seatId) continue;
			if (filter === 'decisions' && !e.decision) continue;
			if (filter === 'notable' && (e.kind === 'decision' || e.kind === 'segment_started')) continue;
			out.push(e);
		}
		return out;
	});
</script>

<section class="stream" aria-labelledby="{uid}-h">
	<div class="spread head">
		<h3 id="{uid}-h">Events{#if seatId}: {seatName(match, seatId)}{/if}</h3>
		<label class="row small">
			<span class="visually-hidden">Show</span>
			<select bind:value={filter}>
				<option value="all">Everything</option>
				<option value="decisions">Decisions</option>
				<option value="notable">Knockouts, refusals, rulings</option>
			</select>
		</label>
	</div>
	{#if shown.length === 0}
		<p class="muted small">No events yet.</p>
	{:else}
		<ol class="list" aria-live="off">
			{#each shown as event (event.id)}
				<li class={['event', event.kind]}>
					<div class="meta">
						<span class={['tag', TONE[event.kind] ?? '']}>{KIND[event.kind]}</span>
						<span class="tiny muted num">step {event.step} · {timeOfDay(event.at)}</span>
					</div>
					<div class="text">{event.text}</div>
					{#if event.decision?.say}
						<blockquote class="say">“{event.decision.say}”</blockquote>
					{/if}
					{#if event.decision?.reason}
						<div class="tiny muted">Reason: {event.decision.reason}</div>
					{/if}
					{#if event.decision?.memo || event.decision?.raw}
						<details class="tiny">
							<summary>Memo and raw answer (private to this seat and organizers)</summary>
							{#if event.decision.memo}<p><strong>Memo:</strong> {event.decision.memo}</p>{/if}
							{#if event.decision.raw}<pre>{event.decision.raw}</pre>{/if}
						</details>
					{/if}
				</li>
			{/each}
		</ol>
	{/if}
</section>

<style>
	.head {
		margin-bottom: 0.4rem;
	}
	.head h3 {
		margin: 0;
	}
	.head select {
		width: auto;
		min-height: 1.9rem;
		padding: 0.1rem 0.4rem;
		font-size: 0.85rem;
	}
	.list {
		list-style: none;
		margin: 0;
		padding: 0;
		max-height: 26rem;
		overflow-y: auto;
		display: grid;
		gap: 1px;
		background: var(--border);
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}
	.event {
		background: var(--surface);
		padding: 0.45rem 0.6rem;
		display: grid;
		gap: 0.2rem;
		font-size: 0.88rem;
	}
	.event.knockout {
		background: var(--bad-bg);
		font-weight: 600;
	}
	.meta {
		display: flex;
		gap: 0.5rem;
		align-items: center;
	}
	.say {
		margin: 0;
		padding-left: 0.6rem;
		border-left: 3px solid var(--accent);
		color: var(--text);
		font-style: italic;
	}
	details pre {
		background: var(--surface-2);
		padding: 0.4rem;
		border-radius: 4px;
		margin-top: 0.3rem;
	}
</style>
