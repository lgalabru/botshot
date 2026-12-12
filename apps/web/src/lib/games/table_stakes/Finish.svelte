<script lang="ts">
	// The finish, drawn in place of the table once one seat is left or the bell rings: the winner
	// and how it won, the final table with each seat's last stack and when the others bust, every
	// stack over the match, and the match in numbers once the result is in.
	import type { ModuleStageResult } from '../../api/types.ts';
	import PriceChart, { type PriceLine } from '../../show/PriceChart.svelte';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { TsPublic } from './types.ts';
	import { BY_WORDS, chips, finalRows, ordinal, readSummary, signedChips } from './view.ts';

	let {
		pub,
		stacks,
		ended,
		result,
		seatName,
		mySeatId = null
	}: {
		pub: TsPublic;
		stacks: { seat_id: string; name: string; points: [number, number][] }[];
		ended: { winner: string | null; by: string; hands: number; text: string } | null;
		result: ModuleStageResult | null;
		seatName: (id: string | null) => string;
		mySeatId?: string | null;
	} = $props();

	let box = $state(0);
	const rows = $derived(finalRows(pub));
	const winner = $derived(rows.find((r) => r.seat.seat_id === ended?.winner) ?? rows[0] ?? null);
	const top = $derived(Math.max(1, ...rows.map((r) => r.seat.stack)));
	const summary = $derived(result ? readSummary(result.summary) : null);
	const lines = $derived<PriceLine[]>(stacks.map((s) => ({ label: s.name, points: s.points, color: seatColor(s.seat_id) })));
</script>

<section class="finish" aria-label="Final result">
	<div class="left">
		{#if winner}
			<div class="crown" style:--c={seatColor(winner.seat.seat_id)}>
				<SeatAvatar seatId={winner.seat.seat_id} size={88} ring />
				<div class="words">
					<div class="kicker">Winner · {BY_WORDS[ended?.by ?? 'bell'] ?? ended?.by}</div>
					<div class={['name', { long: winner.seat.name.length > 22 }]} title={winner.seat.name}>{winner.seat.name}</div>
					<div class="line">
						<b class="num">{chips(winner.seat.stack)}</b> chips after <b class="num">{ended?.hands ?? pub.hand}</b> hands ·
						{winner.seat.stats.bluffs} {winner.seat.stats.bluffs === 1 ? 'bluff' : 'bluffs'} · {winner.seat.stats.fills} fills
					</div>
				</div>
			</div>
		{/if}
		<ol class="final" aria-label="Final table">
			{#each rows as r (r.seat.seat_id)}
				<li class={[r.seat.status, { me: r.seat.seat_id === mySeatId }]} style:--c={seatColor(r.seat.seat_id)}>
					<span class="rk num">{ordinal(r.rank)}</span>
					<SeatAvatar seatId={r.seat.seat_id} size={24} out={r.seat.status === 'out'} />
					<span class="who" title={r.seat.name}>{r.seat.name}</span>
					<span class="bar"><i style:width="{(Math.max(0, r.seat.stack) / top) * 100}%"></i></span>
					<span class="stack num">{chips(r.seat.stack)}</span>
					<span class="how">{r.label}</span>
				</li>
			{/each}
		</ol>
	</div>
	<div class="right">
		<h4>Every stack over the match</h4>
		<div class="chart" bind:clientHeight={box}>
			{#if box > 60 && lines.some((l) => l.points.length > 1)}
				<PriceChart {lines} height={box - 4} label="Each seat's stack after every hand" xFormat={(x) => (Number.isInteger(x) ? `H${x}` : '')} yFormat={(v) => chips(v)} />
			{/if}
		</div>
		{#if summary}
			<dl class="facts">
				<div><dt>Hands</dt><dd class="num">{summary.hands}</dd></div>
				<div><dt>Blind levels</dt><dd class="num">{summary.levels}{#if summary.crowd_levels}<small>· {summary.crowd_levels} by the crowd</small>{/if}</dd></div>
				<div><dt>Lots traded</dt><dd class="num">{chips(summary.volume)}</dd></div>
				{#if summary.biggest_swing}
					<div><dt>Biggest swing</dt><dd><span class="num">{signedChips(summary.biggest_swing.delta)}</span><small>{seatName(summary.biggest_swing.seat_id)}, hand {summary.biggest_swing.hand}</small></dd></div>
				{/if}
				<div><dt>Bust pools paid</dt><dd class="num">{summary.crowd.pools_paid}<small>· {chips(summary.crowd.paid_out)} chips</small></dd></div>
				<div><dt>Deals checked</dt><dd class="num">{summary.deals_verified}<small>of {summary.hands}</small></dd></div>
			</dl>
		{:else if ended}
			<p class="ended">{ended.text}</p>
		{/if}
	</div>
</section>

<style>
	.finish {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.15fr);
		gap: 1.2rem;
		min-height: 0;
		padding: 1.1rem 1.3rem;
		border-radius: var(--radius);
		background:
			radial-gradient(70% 60% at 20% 0%, color-mix(in srgb, var(--gold) 18%, transparent), transparent 70%),
			var(--stage-panel);
		border: 1px solid color-mix(in srgb, var(--gold) 40%, var(--stage-line));
		animation: enter 0.6s cubic-bezier(0.2, 0.9, 0.2, 1);
	}
	@keyframes enter {
		from {
			opacity: 0;
			transform: translateY(12px);
		}
		to {
			opacity: 1;
			transform: none;
		}
	}
	.left,
	.right {
		display: grid;
		gap: 0.9rem;
		min-height: 0;
		min-width: 0;
	}
	.left {
		grid-template-rows: auto minmax(0, 1fr);
	}
	.right {
		grid-template-rows: auto minmax(0, 1fr) auto;
	}
	.crown {
		display: flex;
		align-items: center;
		gap: 1.1rem;
		min-width: 0;
	}
	.words {
		min-width: 0;
	}
	.kicker {
		font-size: 0.82rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--gold);
	}
	.name {
		font-family: var(--display);
		font-weight: 900;
		font-size: 2.7rem;
		line-height: 1.05;
		color: color-mix(in srgb, var(--c) 60%, #fff);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.name.long {
		font-size: 1.7rem;
		white-space: normal;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
	}
	.line {
		color: var(--text-2);
	}
	.line b {
		color: var(--text);
		font-size: 1.15rem;
	}
	.final {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: start;
		gap: 0.3rem;
		min-height: 0;
		overflow: hidden;
	}
	.final li {
		display: grid;
		grid-template-columns: 2.4rem auto minmax(0, 1fr) minmax(0, 9rem) 4.2rem 7.6rem;
		align-items: center;
		gap: 0.6rem;
		padding: 0.4rem 0.6rem;
		border-radius: 8px;
		background: color-mix(in srgb, var(--text) 4%, transparent);
		border-left: 3px solid var(--c);
	}
	.final li.winner {
		background: color-mix(in srgb, var(--gold) 16%, transparent);
		border-left-color: var(--gold);
	}
	.final li.out {
		opacity: 0.7;
	}
	.final li.me {
		outline: 2px solid var(--accent);
	}
	.rk {
		font-weight: 850;
		color: var(--text-2);
	}
	.winner .rk {
		color: var(--gold);
	}
	.who {
		font-weight: 750;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.bar {
		height: 0.6rem;
		border-radius: 3px;
		background: color-mix(in srgb, var(--text) 8%, transparent);
		overflow: hidden;
	}
	.bar i {
		display: block;
		height: 100%;
		background: var(--c);
	}
	.stack {
		text-align: right;
		font-weight: 850;
		font-size: 1.05rem;
	}
	.how {
		font-size: 0.78rem;
		color: var(--text-3);
		white-space: nowrap;
	}
	.winner .how {
		color: var(--gold);
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.08em;
	}
	h4 {
		margin: 0;
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.chart {
		min-height: 0;
	}
	.facts {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.6rem 1rem;
		margin: 0;
	}
	dt {
		font-size: 0.66rem;
		color: var(--text-3);
		text-transform: uppercase;
		letter-spacing: 0.08em;
	}
	dd {
		margin: 0;
		font-weight: 850;
		font-size: 1.2rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	dd small {
		/* Svelte drops the leading space inside the tag. */
		margin-left: 0.3em;
		font-size: 0.75rem;
		font-weight: 600;
		color: var(--text-2);
	}
	.ended {
		margin: 0;
		color: var(--text-2);
	}
	@container ts (max-width: 900px) {
		.finish {
			grid-template-columns: minmax(0, 1fr);
		}
		.right {
			grid-template-rows: auto 16rem auto;
		}
		.final li {
			grid-template-columns: 2.2rem auto minmax(0, 1fr) 4rem;
		}
		.final .bar,
		.final .how {
			display: none;
		}
		.facts {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.finish {
			animation: none;
		}
	}
</style>
