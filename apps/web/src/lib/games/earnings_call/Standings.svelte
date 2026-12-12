<script lang="ts">
	// Between calls and at the end: the standings by bankroll with each seat's result in the call
	// that just ended, every bankroll over the match, and what the call turned out to be.
	import PriceChart, { type PriceLine } from '../../show/PriceChart.svelte';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { EcPublic } from './types.ts';
	import type { StandingRow } from './view.ts';
	import { change, credits, kindWords, ordinal, pct, price, signedCredits, toneColor } from './view.ts';

	let {
		rows,
		pub,
		finished,
		lastPrice,
		bestQuestion,
		mySeatId = null,
		start
	}: {
		rows: StandingRow[];
		pub: EcPublic;
		finished: boolean;
		lastPrice: number;
		bestQuestion: { no: number; text: string; move: number } | null;
		mySeatId?: string | null;
		start: number;
	} = $props();

	let chartH = $state(0);
	const top = $derived(rows[0] ?? null);
	const max = $derived(Math.max(start, ...rows.map((r) => r.bankroll)));
	const lines = $derived<PriceLine[]>(
		rows.map((r) => ({ label: r.name, color: seatColor(r.seat_id), points: r.path.map((v, i): [number, number] => [i, v]) }))
	);
	const truth = $derived(pub.truth);
</script>

<section class={['standings', { finished }]} aria-label={finished ? 'Final standings' : 'Standings'}>
	<div class="left">
		{#if finished && top}
			<div class="hero" style:--c={seatColor(top.seat_id)}>
				<SeatAvatar seatId={top.seat_id} size={72} ring />
				<div class="ht">
					<span class="kicker">Winner · the richest after {pub.call.of} call{pub.call.of === 1 ? '' : 's'}</span>
					<h2 title={top.name}>{top.name}</h2>
					<span class="hs num"><b>{credits(top.bankroll)}</b> credits · {signedCredits(top.total)} over the match</span>
				</div>
			</div>
		{:else}
			<div class="head">
				<span class="kicker">Standings after call {pub.call.no} of {pub.call.of}</span>
				<h2>{pub.call.no < pub.call.of ? `Call ${pub.call.no + 1} is next` : 'The match is over'}</h2>
			</div>
		{/if}
		<div class="cols"><span>Bankroll</span><span>This call</span><span>Match</span></div>
		<ol>
			{#each rows as r (r.seat_id)}
				<li class={{ me: r.seat_id === mySeatId, winner: r.winner, out: r.out }} style:--c={seatColor(r.seat_id)}>
					<span class="rk">{ordinal(r.rank)}</span>
					<SeatAvatar seatId={r.seat_id} size={24} out={r.out} />
					<span class="nm" title={r.name}>{r.name}</span>
					<span class="bar" aria-hidden="true"><i style:width="{(Math.max(0, r.bankroll) / max) * 100}%"></i></span>
					<span class="v num">{credits(r.bankroll)}</span>
					<span class={['d', 'num', r.last > 0.5 ? 'up' : r.last < -0.5 ? 'down' : '']}>{signedCredits(r.last)}</span>
					<span class={['d', 'num', r.total > 0.5 ? 'up' : r.total < -0.5 ? 'down' : '']}>{r.out ? 'out' : signedCredits(r.total)}</span>
				</li>
			{/each}
		</ol>
	</div>

	<div class="right">
		<div class="chart" bind:clientHeight={chartH}>
			<h3>Every bankroll, call by call</h3>
			{#if lines.length && (lines[0]?.points.length ?? 0) > 1}
				<PriceChart {lines} height={Math.max(140, chartH - 30)} label="Each seat's bankroll after every call" xFormat={(x) => (Number.isInteger(x) ? (x === 0 ? 'Start' : `Call ${x}`) : '')} yFormat={(v) => credits(v)} />
			{/if}
		</div>
		{#if truth}
			<div class="recap" style:--tone={toneColor(truth.tone)}>
				<div class="rt">
					<span class="tk">{pub.call.ticker}</span>
					<b>{pub.call.company}</b>
					<span class="kind">{kindWords(truth.kind)}</span>
				</div>
				<p>{truth.hidden}</p>
				<dl>
					<div><dt>Opened</dt><dd class="num">{price(pub.call.open)}</dd></div>
					<div><dt>Last trade</dt><dd class="num">{price(lastPrice)}</dd></div>
					<div><dt>True value</dt><dd class="num tone">{price(truth.v)} <small>{pct(change(lastPrice, truth.v))}</small></dd></div>
					<div><dt>Answers</dt><dd class="num">{pub.answers.length}</dd></div>
				</dl>
				{#if bestQuestion}
					<p class="bq"><span>Question that moved it most</span> “{bestQuestion.text}” <b class="num">{pct(bestQuestion.move)}</b></p>
				{/if}
				{#if pub.crowd.board[0]}
					<p class="bq"><span>Crowd's best</span> {pub.crowd.board[0].name} <b class="num">{pub.crowd.board[0].label}</b> over the match</p>
				{/if}
			</div>
		{/if}
	</div>
</section>

<style>
	.standings {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 1.2rem;
		min-height: 0;
		padding: 1rem 1.2rem;
		border-radius: var(--radius);
		background:
			radial-gradient(60% 60% at 0% 0%, color-mix(in srgb, var(--accent-game, #c95fb3) 14%, transparent), transparent 70%),
			var(--stage-panel);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.standings.finished {
		border-color: color-mix(in srgb, var(--gold) 45%, transparent);
	}
	.left,
	.right {
		display: flex;
		flex-direction: column;
		gap: 0.6rem;
		min-height: 0;
		min-width: 0;
	}
	.kicker {
		font-size: 0.74rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--accent-game, #c95fb3);
	}
	.finished .kicker {
		color: var(--gold);
	}
	h2 {
		margin: 0.1rem 0 0;
		font-family: var(--display);
		font-size: 2rem;
		font-weight: 900;
		line-height: 1.1;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.hero {
		display: flex;
		align-items: center;
		gap: 1rem;
		padding: 0.7rem 0.9rem;
		border-radius: var(--radius);
		background: linear-gradient(90deg, color-mix(in srgb, var(--gold) 16%, transparent), transparent);
		min-width: 0;
	}
	.ht {
		display: grid;
		min-width: 0;
	}
	.hero h2 {
		font-size: 2.5rem;
		color: var(--c);
	}
	.hs {
		font-size: 0.95rem;
		color: var(--text-2);
	}
	.hs b {
		font-family: var(--display);
		font-size: 1.3rem;
		color: var(--text);
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 5.5rem 5rem 5rem;
		gap: 0.6rem;
		padding: 0 0.6rem;
		font-size: 0.62rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-3);
		text-align: right;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
		align-content: start;
		min-height: 0;
		overflow: hidden;
	}
	li {
		display: grid;
		grid-template-columns: 2.2rem auto minmax(0, 1fr) minmax(3rem, 6rem) 5.5rem 5rem 5rem;
		align-items: center;
		gap: 0.6rem;
		padding: 0.4rem 0.6rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--text) 4%, transparent);
		border-left: 3px solid var(--c);
		animation: rise 0.45s ease-out backwards;
	}
	li:nth-child(2) {
		animation-delay: 0.05s;
	}
	li:nth-child(3) {
		animation-delay: 0.1s;
	}
	li:nth-child(n + 4) {
		animation-delay: 0.15s;
	}
	li.winner {
		background: color-mix(in srgb, var(--gold) 18%, transparent);
	}
	li.me {
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 60%, transparent);
	}
	li.out {
		opacity: 0.55;
	}
	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(8px);
		}
	}
	.rk {
		font-weight: 850;
		color: var(--text-2);
	}
	.nm {
		font-weight: 800;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.bar {
		height: 7px;
		border-radius: 4px;
		background: color-mix(in srgb, var(--text) 8%, transparent);
		overflow: hidden;
	}
	.bar i {
		display: block;
		height: 100%;
		background: var(--c);
	}
	.v {
		font-family: var(--display);
		font-size: 1.15rem;
		font-weight: 850;
		text-align: right;
	}
	.d {
		text-align: right;
		font-weight: 800;
		color: var(--text-3);
	}
	.d.up {
		color: var(--up);
	}
	.d.down {
		color: var(--down);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	.chart {
		flex: 1;
		min-height: 0;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
	}
	h3 {
		margin: 0 0 0.3rem;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.recap {
		display: grid;
		gap: 0.4rem;
		padding: 0.7rem 0.85rem;
		border-radius: var(--radius);
		border-top: 4px solid var(--tone);
		background: color-mix(in srgb, var(--tone) 7%, transparent);
	}
	.rt {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-width: 0;
	}
	.rt b {
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.tk {
		font-family: var(--mono);
		font-weight: 800;
		font-size: 0.8rem;
		padding: 0 0.35rem;
		border-radius: 4px;
		background: var(--accent-game, #c95fb3);
		color: #1a0716;
	}
	.kind {
		margin-left: auto;
		flex: none;
		font-size: 0.7rem;
		font-weight: 900;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--tone);
	}
	.recap p {
		margin: 0;
		font-size: 0.95rem;
		line-height: 1.35;
	}
	dl {
		margin: 0;
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 0.5rem;
	}
	dt {
		font-size: 0.62rem;
		font-weight: 850;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-family: var(--display);
		font-size: 1.15rem;
		font-weight: 850;
	}
	dd.tone {
		color: var(--tone);
	}
	dd small {
		font-size: 0.75rem;
		color: var(--text-2);
	}
	.recap .bq {
		font-size: 0.82rem;
		color: var(--text-2);
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.bq span {
		font-size: 0.62rem;
		font-weight: 850;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-3);
		margin-right: 0.3rem;
	}
	.bq b {
		color: var(--text);
	}
	@media (prefers-reduced-motion: reduce) {
		li {
			animation: none;
		}
	}
	@container ec (max-width: 900px) {
		.standings {
			grid-template-columns: minmax(0, 1fr);
			padding: 0.7rem;
		}
		.chart {
			min-height: 16rem;
		}
	}
	@container ec (max-width: 620px) {
		li {
			grid-template-columns: 2rem auto minmax(0, 1fr) 4.6rem 4.2rem;
		}
		li .bar,
		li .d:last-child {
			display: none;
		}
		.cols {
			grid-template-columns: minmax(0, 1fr) 4.6rem 4.2rem;
		}
		.cols span:last-child {
			display: none;
		}
		.hero h2 {
			font-size: 1.7rem;
		}
		dl {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
</style>
