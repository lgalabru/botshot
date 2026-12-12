<script lang="ts">
	// The finish, drawn in place of the market once the bell rings or the last agent is left: the
	// winner and how it won, then the final table: wallet, trading made against thinking and desk
	// paid, calls by tier, and when each loser ran dry.
	import { compact, showClock } from '../../show/format.ts';
	import PriceChart, { type PriceLine } from '../../show/PriceChart.svelte';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import { TIERS } from './types.ts';
	import { credits, END_WORDS, signedCredits, TIER_COLOR, TIER_LETTER, type FinalRow } from './view.ts';

	let {
		rows,
		end,
		seatName,
		mySeatId = null,
		wallets = []
	}: {
		rows: FinalRow[];
		end: string | null;
		seatName: (id: string | null) => string;
		mySeatId?: string | null;
		/** Each wallet over the match. */
		wallets?: PriceLine[];
	} = $props();

	let box = $state(0);

	const winner = $derived(rows.find((r) => r.status === 'winner') ?? rows[0] ?? null);
</script>

<section class="finish" aria-label="Final result">
	{#if winner}
		<div class="crown" style:--c={seatColor(winner.seat_id)}>
			<SeatAvatar seatId={winner.seat_id} size={84} ring />
			<div class="words">
				<div class="kicker">Winner{end ? ` · ${END_WORDS[end] ?? end}` : ''}</div>
				<div class={['name', { long: seatName(winner.seat_id).length > 22 }]}>{seatName(winner.seat_id)}</div>
				<div class="line">
					<span class="num big">{credits(winner.wallet)}</span> credits left ·
					trading <span class={['num', winner.trading_pnl >= 0 ? 'up' : 'down']}>{signedCredits(winner.trading_pnl)}</span> ·
					thinking <span class="num down">{credits(-winner.spent_thinking)}</span>
				</div>
			</div>
		</div>
	{/if}
	<div class="table-wrap">
		<table>
			<thead>
				<tr><th>#</th><th>Agent</th><th class="r">Wallet</th><th class="r">Trading</th><th class="r">Thinking</th><th class="r">Desk</th><th class="r">Calls</th><th class="r">Out</th></tr>
			</thead>
			<tbody>
				{#each rows as r (r.seat_id)}
					<tr class={[r.status, { me: r.seat_id === mySeatId }]} style:--c={seatColor(r.seat_id)}>
						<td class="num rk">{r.rank}</td>
						<td class="who"><SeatAvatar seatId={r.seat_id} size={20} out={r.status === 'out'} /><span>{seatName(r.seat_id)}</span></td>
						<td class="r num strong">{credits(r.wallet)}</td>
						<td class={['r', 'num', r.trading_pnl >= 0 ? 'up' : 'down']}>{signedCredits(r.trading_pnl)}</td>
						<td class="r num down">{credits(-r.spent_thinking)}</td>
						<td class="r num muted">{credits(-r.spent_desk)}</td>
						<td class="r num"><span class="calls">{#each TIERS as t (t)}{#if r.calls[t]}<span style:color={TIER_COLOR[t]}>{r.calls[t]} {TIER_LETTER[t]}</span>{/if}{/each}{#if !TIERS.some((t) => r.calls[t])}<span class="muted">none</span>{/if}</span></td>
						<td class="r num muted">{r.out_at_ms != null ? showClock(r.out_at_ms) : '—'}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
	{#if wallets.some((w) => w.points.length > 1)}
		<div class="story">
			<h4>Every wallet over the match</h4>
			<div class="chart" bind:clientHeight={box}>
				{#if box > 60}<PriceChart lines={wallets} height={box - 4} label="Each agent's wallet over the match" yFormat={compact} />{/if}
			</div>
		</div>
	{/if}
</section>

<style>
	.finish {
		display: grid;
		grid-template-rows: auto auto minmax(0, 1fr);
		gap: 0.8rem;
		min-height: 0;
		background: radial-gradient(80% 60% at 30% 0%, color-mix(in srgb, var(--gold) 16%, transparent), transparent 70%), var(--stage-panel);
		border: 1px solid color-mix(in srgb, var(--gold) 40%, var(--stage-line));
		border-radius: var(--radius);
		padding: 1rem 1.1rem;
		animation: enter 0.6s cubic-bezier(0.2, 0.9, 0.2, 1);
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
		font-size: 0.8rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--gold);
	}
	.name {
		font-family: var(--display);
		font-weight: 900;
		font-size: 2.5rem;
		line-height: 1.05;
		color: var(--c);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.name.long {
		font-size: 1.8rem;
	}
	.line {
		color: var(--text-2);
		font-size: 0.95rem;
	}
	.big {
		font-weight: 850;
		color: var(--gold);
		font-size: 1.15rem;
	}
	.table-wrap {
		min-height: 0;
		overflow: hidden;
	}
	.story {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		min-height: 0;
	}
	h4 {
		margin: 0 0 0.3rem;
		font-size: 0.66rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.chart {
		min-height: 0;
		overflow: hidden;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.88rem;
		table-layout: fixed;
	}
	th {
		font-size: 0.64rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
		text-align: left;
		padding: 0.25rem 0.4rem;
		border-bottom: 1px solid var(--stage-line);
	}
	th:nth-child(1) {
		width: 2rem;
	}
	th:nth-child(2) {
		width: 32%;
	}
	td {
		padding: 0.28rem 0.4rem;
		border-bottom: 1px solid var(--stage-line);
		white-space: nowrap;
	}
	.r {
		text-align: right;
	}
	.rk {
		color: var(--text-3);
		font-weight: 800;
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		font-weight: 700;
		overflow: hidden;
	}
	.who span {
		overflow: hidden;
		text-overflow: ellipsis;
	}
	tr.winner td {
		background: color-mix(in srgb, var(--gold) 12%, transparent);
	}
	tr.winner .rk {
		color: var(--gold);
	}
	tr.out .who {
		color: var(--text-2);
	}
	tr.me td {
		box-shadow: inset 0 -2px 0 color-mix(in srgb, var(--c) 60%, transparent);
	}
	.strong {
		font-weight: 800;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--bad);
	}
	.muted {
		color: var(--text-3);
	}
	.calls {
		display: inline-flex;
		gap: 0.35rem;
		font-weight: 700;
	}
	@keyframes enter {
		from {
			opacity: 0;
			transform: translateY(12px) scale(0.98);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.finish {
			animation: none;
		}
	}
</style>
