<script lang="ts">
	// Every agent's wallet as a fuel gauge, best first. The gauge drains as the agent pays for its
	// thinking and the desk; the hatched end is credit held in escrow for a call in flight. Beside
	// it: what the agent burns a minute and how long that lasts, thinking spent against trading
	// made, its positions, and whether it is thinking right now. A call that settles pops its
	// charge beside the wallet.
	import { flip } from 'svelte/animate';
	import { prefersReducedMotion } from 'svelte/motion';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import TickNumber from '../../show/TickNumber.svelte';
	import { SYMS } from './types.ts';
	import { credits, dryText, signedCredits, TIER_COLOR, TIER_LETTER, TRIGGER_WORD, type SeatRow } from './view.ts';

	let {
		rows,
		mySeatId = null,
		dense = false,
		over = false
	}: { rows: SeatRow[]; mySeatId?: string | null; dense?: boolean; over?: boolean } = $props();

	const duration = $derived(prefersReducedMotion.current ? 0 : 450);
	const pos = (n: number) => { const a = Math.abs(n); return a >= 10 ? Math.round(a).toString() : a.toFixed(1); };
	const live = $derived(rows.filter((r) => r.agent.status !== 'out').length);
</script>

<section class={['wallets', { dense }]} aria-label="Wallets">
	<header>
		<h3>Wallets</h3>
		<span class="cols"><span>burn / min</span><span>credits</span></span>
	</header>
	<ol>
		{#each rows as row (row.agent.seat_id)}
			{@const a = row.agent}
			<li
				class={['row', over && row.danger !== 'out' ? 'safe' : row.danger, { me: a.seat_id === mySeatId, winner: a.status === 'winner', thinking: !!a.thinking }]}
				style:--c={seatColor(a.seat_id)}
				animate:flip={{ duration }}
			>
				<span class="rank num">{a.status === 'out' ? '✕' : row.rank}</span>
				<SeatAvatar seatId={a.seat_id} size={dense ? 26 : 32} out={a.status === 'out'} ring={a.status === 'winner'} />
				<div class="body">
					<div class="line1">
						<span class="name">{a.name}</span>
						{#if row.settled}
							{#key row.settled.event_id}
								<span class={['pop', { wasted: row.settled.status !== 'ok' }]} style:--t={TIER_COLOR[row.settled.tier]}>
									<b>{TIER_LETTER[row.settled.tier]}</b>
									<span class="num">−{credits(row.settled.charge)}</span>
									{row.settled.status === 'ok' ? '' : row.settled.status}
								</span>
							{/key}
						{:else if a.thinking}
							<span class="think" style:--t={TIER_COLOR[a.thinking.tier]} title="Thinking: a {a.thinking.tier} call about {TRIGGER_WORD[a.thinking.trigger]}">
								<i class="dot" aria-hidden="true"></i>
								<b>{TIER_LETTER[a.thinking.tier]}</b>
								<span class="tw">{a.thinking.trigger}</span>
								<span class="num held">{credits(a.thinking.reserved)} held</span>
							</span>
						{:else if a.status === 'out'}
							<span class="outword">out {a.out_at_ms != null ? dryText(a.out_at_ms) : ''}</span>
						{:else if a.status === 'winner'}
							<span class="winword">winner</span>
						{:else if !over && (row.danger === 'critical' || row.danger === 'low')}
							<span class={['dry', row.danger]}>dry in {dryText(row.dryInMs)}</span>
						{/if}
					</div>
					<div class="line2">
						<div class="gauge" role="meter" aria-label="{a.name}'s wallet" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(row.fuel * 100)}>
							<i class="fill" style:width="{row.fuel * 100}%"></i>
							{#if row.held > 0}<i class="escrow" style:left="{Math.max(0, row.fuel - row.held) * 100}%" style:width="{Math.min(row.fuel, row.held) * 100}%"></i>{/if}
							<span class="ticks" aria-hidden="true"><b></b><b></b><b></b></span>
						</div>
						<span class="burn num" title="Spent in the last minute: thinking and the desk fee">{a.status === 'out' ? '—' : `−${credits(a.burn_per_min)}`}</span>
					</div>
					<div class="line3">
						<span class="pnl">
							<span class="k">think</span><span class="num bad">{credits(-a.spent_thinking)}</span>
							<span class="k">trade</span><span class={['num', a.trading_pnl >= 0 ? 'up' : 'bad']}>{signedCredits(a.trading_pnl)}</span>
						</span>
						<span class="pos">
							{#each SYMS as s (s)}
								{#if a.positions[s] !== 0}<span class={['p', a.positions[s] > 0 ? 'long' : 'short']} title="{s}: {a.positions[s] > 0 ? 'long' : 'short'} {pos(a.positions[s])}">{s}{a.positions[s] > 0 ? '▲' : '▼'}</span>{/if}
							{/each}
							{#if SYMS.every((s) => a.positions[s] === 0)}<span class="p flat">flat</span>{/if}
						</span>
					</div>
				</div>
				<div class="wallet">
					<!-- A seat goes out on the step its wallet reaches zero or below; closing its positions
					     can leave it a few credits under. The gauge says "empty"; the results table and
					     the record keep the exact figure. -->
					<span class="num big"><TickNumber value={a.status === 'out' ? Math.max(0, a.wallet) : a.wallet} format={credits} /></span>
				</div>
			</li>
		{/each}
	</ol>
	{#if !over && !dense}<footer class="tiny">{live} of {rows.length} still running · gauge: wallet against the starting stake</footer>{/if}
</section>

<style>
	.wallets {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		grid-template-rows: auto minmax(0, 1fr) auto;
		min-height: 0;
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-radius: var(--radius);
		padding: 0.55rem 0.6rem 0.4rem;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		padding: 0 0.2rem 0.35rem;
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.cols {
		display: flex;
		gap: 1.6rem;
		font-size: 0.62rem;
		font-weight: 700;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-auto-rows: minmax(0, 1fr);
		gap: 0.3rem;
		min-height: 0;
	}
	.row {
		position: relative;
		display: grid;
		grid-template-columns: 1.4rem auto minmax(0, 1fr) 6.2rem;
		align-items: center;
		gap: 0.55rem;
		padding: 0.3rem 0.55rem 0.3rem 0.45rem;
		border-radius: 8px;
		background: color-mix(in srgb, var(--c) 7%, transparent);
		border-left: 3px solid var(--c);
		min-height: 0;
		max-height: 6.5rem;
		overflow: hidden;
		transition: background 0.4s;
	}
	.row.me {
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--c) 60%, transparent);
	}
	.row.winner {
		background: color-mix(in srgb, var(--gold) 16%, transparent);
		border-left-color: var(--gold);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--gold) 55%, transparent);
	}
	.row.out {
		opacity: 0.45;
		background: transparent;
		filter: grayscale(0.7);
	}
	.row.critical {
		background: color-mix(in srgb, var(--bad) 14%, transparent);
	}
	.rank {
		font-family: var(--display);
		font-weight: 800;
		font-size: 1rem;
		text-align: center;
		color: var(--text-2);
	}
	.winner .rank {
		color: var(--gold);
	}
	.body {
		display: grid;
		gap: 0.22rem;
		min-width: 0;
		line-height: 1.2;
	}
	.line1 {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-width: 0;
		line-height: 1.15;
	}
	.name {
		font-weight: 750;
		font-size: 0.98rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
		flex: 0 1 auto;
	}
	.think {
		flex: none;
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		padding: 0.05rem 0.45rem 0.05rem 0.35rem;
		border-radius: 999px;
		font-size: 0.7rem;
		font-weight: 700;
		color: var(--t);
		background: color-mix(in srgb, var(--t) 16%, transparent);
		border: 1px solid color-mix(in srgb, var(--t) 45%, transparent);
	}
	.think b {
		font-weight: 900;
	}
	.think .held {
		color: var(--text-2);
		font-weight: 600;
	}
	.dot {
		width: 0.5rem;
		height: 0.5rem;
		border-radius: 50%;
		background: var(--t);
		animation: pulse 1s ease-in-out infinite;
	}
	.dry {
		flex: none;
		font-size: 0.7rem;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		padding: 0.05rem 0.4rem;
		border-radius: 4px;
	}
	.dry.low {
		color: var(--warn);
		background: var(--warn-bg);
	}
	.dry.critical {
		color: #fff;
		background: var(--bad);
		animation: pulse 1.2s ease-in-out infinite;
	}
	.outword,
	.winword {
		flex: none;
		font-size: 0.7rem;
		font-weight: 800;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.winword {
		color: var(--gold);
	}
	.line2 {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 3.6rem;
		align-items: center;
		gap: 0.5rem;
	}
	.gauge {
		position: relative;
		height: 0.72rem;
		border-radius: 999px;
		background: color-mix(in srgb, var(--text) 9%, transparent);
		overflow: hidden;
	}
	.fill {
		position: absolute;
		inset: 0 auto 0 0;
		border-radius: inherit;
		background: linear-gradient(90deg, color-mix(in srgb, var(--up) 70%, #000), var(--up));
		transition:
			width 0.9s cubic-bezier(0.3, 0.7, 0.3, 1),
			background 0.4s;
	}
	.low .fill {
		background: linear-gradient(90deg, color-mix(in srgb, var(--warn) 70%, #000), var(--warn));
	}
	.critical .fill {
		background: linear-gradient(90deg, color-mix(in srgb, var(--bad) 70%, #000), var(--bad));
	}
	.winner .fill {
		background: linear-gradient(90deg, color-mix(in srgb, var(--gold) 70%, #000), var(--gold));
	}
	.escrow {
		position: absolute;
		top: 0;
		bottom: 0;
		background: repeating-linear-gradient(-45deg, rgba(255, 255, 255, 0.55) 0 3px, transparent 3px 6px);
		transition:
			left 0.9s,
			width 0.9s;
	}
	.ticks {
		position: absolute;
		inset: 0;
		display: flex;
		justify-content: space-evenly;
		pointer-events: none;
	}
	.ticks b {
		width: 1px;
		background: color-mix(in srgb, var(--stage-bg) 70%, transparent);
	}
	.burn {
		font-size: 0.8rem;
		font-weight: 700;
		text-align: right;
		color: var(--text-2);
	}
	.critical .burn {
		color: var(--bad);
	}
	.line3 {
		display: flex;
		justify-content: space-between;
		gap: 0.4rem;
		font-size: 0.72rem;
		color: var(--text-2);
		white-space: nowrap;
		min-width: 0;
		overflow: hidden;
	}
	/* The chips never clip; the figures give way first. */
	.pnl {
		display: inline-flex;
		gap: 0.3rem;
		align-items: baseline;
		min-width: 0;
		overflow: hidden;
	}
	.pnl .k {
		color: var(--text-3);
		font-size: 0.64rem;
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}
	.pnl .k + .num {
		margin-right: 0.2rem;
	}
	.bad {
		color: var(--bad);
	}
	.up {
		color: var(--up);
	}
	.pos {
		display: inline-flex;
		flex-shrink: 0;
		gap: 0.2rem;
	}
	.p {
		font-variant-numeric: tabular-nums;
		padding: 0 0.2rem;
		border-radius: 3px;
		font-weight: 650;
	}
	.p.long {
		color: var(--up);
		background: color-mix(in srgb, var(--up) 12%, transparent);
	}
	.p.short {
		color: var(--bad);
		background: color-mix(in srgb, var(--bad) 12%, transparent);
	}
	.p.flat {
		color: var(--text-3);
	}
	.wallet {
		position: relative;
		text-align: right;
	}
	.big {
		font-family: var(--display);
		font-weight: 850;
		font-size: 1.45rem;
		letter-spacing: -0.01em;
	}
	.critical .big {
		color: var(--bad);
	}
	.winner .big {
		color: var(--gold);
	}
	.pop {
		flex: none;
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		padding: 0.05rem 0.45rem;
		border-radius: 999px;
		font-size: 0.72rem;
		font-weight: 700;
		white-space: nowrap;
		color: var(--text);
		background: color-mix(in srgb, var(--t) 22%, transparent);
		border: 1px solid color-mix(in srgb, var(--t) 60%, transparent);
		animation: land 3.4s ease-out forwards;
	}
	.pop b {
		color: var(--t);
		font-weight: 900;
	}
	.pop .num {
		font-weight: 850;
	}
	.pop.wasted {
		background: var(--bad-bg);
		border-color: var(--bad);
		color: var(--bad);
	}
	footer {
		padding: 0.3rem 0.2rem 0;
		color: var(--text-3);
	}
	/* Twelve rows share about 640 px: every line gives up a little height. */
	.dense ol {
		gap: 0.2rem;
	}
	.dense .row {
		gap: 0.45rem;
		padding-block: 0.1rem;
	}
	.dense .body,
	.dense .line1 {
		line-height: 1.1;
	}
	.dense .name {
		font-size: 0.88rem;
	}
	.dense .big {
		font-size: 1.2rem;
	}
	.dense .body {
		gap: 0.1rem;
	}
	.dense .gauge {
		height: 0.48rem;
	}
	.dense .line3 {
		font-size: 0.66rem;
	}
	/* A phone: the figures go and the chips keep their room. */
	@container burn (max-width: 760px) {
		.pnl {
			display: none;
		}
		.line3 {
			justify-content: flex-start;
		}
	}
	@keyframes pulse {
		50% {
			opacity: 0.45;
		}
	}
	@keyframes land {
		0% {
			opacity: 0;
			transform: scale(1.35);
		}
		10% {
			opacity: 1;
			transform: none;
		}
		80% {
			opacity: 1;
		}
		100% {
			opacity: 0.25;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.fill,
		.escrow {
			transition: none;
		}
		.dot,
		.dry.critical {
			animation: none;
		}
		.pop {
			animation: none;
		}
	}
</style>
