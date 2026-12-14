<script lang="ts">
	// Across the top: the phase and the time left, PICK's reference price, the tip (out now: how
	// many know and the countdown to the jump, glowing; never which way), or the last jump, and the
	// flow bonus window with its pool and countdown. At the end, the winner.
	import type { ModuleStageResult } from '../../api/types.ts';
	import Countdown from '../../show/Countdown.svelte';
	import { showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { countWord, credits, px, signedPct, type TopView } from './view.ts';

	let {
		top,
		ticking,
		rate,
		now,
		result,
		seatName
	}: {
		top: TopView;
		/** False when paused or over: nothing counts down. */
		ticking: boolean;
		rate: number;
		now: number;
		result: ModuleStageResult | null;
		seatName: (id: string | null) => string;
	} = $props();

	const over = $derived(top.phase === 'over');
	const winner = $derived(result?.rows.find((r) => r.rank === 1) ?? null);
	const jump = $derived(top.lastJump);
</script>

<header class={['bar', { over, tipping: !!top.tip }]}>
	<div class="title">
		<span class="eyebrow">Pick-Off</span>
		<span class="big">{top.title}</span>
	</div>

	<div class="ref" aria-label="PICK's reference price">
		<span class="label">PICK <small>ref</small></span>
		<span class="px num">{px(top.ref)}</span>
		<span class={['since', 'num', top.sinceStartPct >= 0 ? 'up' : 'down']}>{signedPct(top.sinceStartPct)} <small>since the open</small></span>
	</div>

	{#if !over}
		<div class="clock">
			{#if top.endsInMs != null}
				<Countdown ms={top.endsInMs} total={top.spanMs} label={top.phase === 'warmup' ? 'opens' : 'left'} running={ticking} {rate} size={64} urgentBelow={top.phase === 'trading' ? 10_000 : 0} />
			{/if}
		</div>
	{/if}

	{#if over}
		<div class="final">
			<span class="label">Final</span>
			{#if winner}
				<span class="who"><SeatAvatar seatId={winner.seat_id} size={30} ring />{seatName(winner.seat_id)}</span>
				<span class="how num">{winner.headline}</span>
			{:else}
				<span class="who">Market closed</span>
			{/if}
		</div>
	{:else if top.tip}
		<div class="tip" role="status">
			<span class="flag">Tip out</span>
			<span class="know"><b class="num">{countWord(top.tip.tipped)}</b> of <span class="num">{top.tip.pool}</span> know where PICK goes</span>
			<span class="jump">
				<span class="label">jump in</span>
				<Countdown ms={top.tip.jump_in_ms} total={top.tipSpanMs} running={ticking} {rate} size={58} urgentBelow={5000} />
			</span>
		</div>
	{:else}
		<div class="calm">
			{#if top.phase === 'warmup'}
				<span class="label">Warm-up</span>
				<span class="line">Makers quote and backfill trades. The crowd and the tips join at the open.</span>
			{:else if jump}
				<span class="label">Last jump · {showClock(Math.max(0, now - jump.at_ms))} ago</span>
				<span class="line num">
					<b class={jump.pct >= 0 ? 'up' : 'down'}>{signedPct(jump.pct)}</b>
					{px(jump.from)} → {px(jump.to)}
					<span class="muted">· tipped took {credits(jump.tipped_take)}</span>
				</span>
			{:else}
				<span class="label">No tip out</span>
				<span class="line">The next jump is secret. A tip goes out before it.</span>
			{/if}
		</div>
	{/if}

	{#if !over}
		<div class="bonus">
			<span class="label">Flow bonus{top.bonus.window > 0 ? ` · window ${top.bonus.window}` : ''}</span>
			{#if top.bonus.window > 0}
				<span class="pool num">{credits(top.bonus.pool)}</span>
				<span class="pays num">pays in {showClock(top.bonus.ends_in_ms + 999)}</span>
			{:else}
				<span class="pays">starts with trading</span>
			{/if}
		</div>
	{/if}
</header>

<style>
	.bar {
		display: grid;
		grid-template-columns: auto auto auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 1.1rem;
		padding: 0.45rem 1rem;
		min-height: 5rem;
		border-radius: var(--radius);
		background: linear-gradient(90deg, color-mix(in srgb, var(--po) 16%, var(--stage-panel)), var(--stage-panel) 42%);
		border: 1px solid var(--stage-line);
		transition: background 0.4s ease;
	}
	.bar.tipping {
		background: linear-gradient(90deg, color-mix(in srgb, var(--tip) 14%, var(--stage-panel)), var(--stage-panel) 55%);
	}
	.bar.over {
		grid-template-columns: auto auto minmax(0, 1fr);
		background: linear-gradient(90deg, color-mix(in srgb, var(--gold) 14%, var(--stage-panel)), var(--stage-panel) 45%);
	}
	.title {
		display: grid;
		min-width: 8.5rem;
	}
	.eyebrow,
	.label {
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	.eyebrow {
		color: var(--po);
	}
	.big {
		font-family: var(--display);
		font-size: 2.1rem;
		font-weight: 900;
		line-height: 1;
		text-transform: uppercase;
		white-space: nowrap;
	}
	.ref {
		display: grid;
		grid-template-columns: auto auto;
		align-items: baseline;
		column-gap: 0.6rem;
	}
	.ref .label {
		grid-column: 1 / -1;
	}
	.ref small {
		font-weight: 700;
		letter-spacing: 0.04em;
		text-transform: none;
		color: var(--text-3);
	}
	.px {
		font-family: var(--display);
		font-size: 2.3rem;
		font-weight: 900;
		line-height: 1;
	}
	.since {
		font-size: 0.85rem;
		font-weight: 800;
		white-space: nowrap;
	}
	.since small {
		font-weight: 600;
		color: var(--text-3);
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.clock {
		display: grid;
		place-items: center;
		min-width: 64px;
	}
	.tip,
	.calm {
		min-width: 0;
		display: grid;
		gap: 0.1rem;
	}
	.tip {
		grid-template-columns: auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.9rem;
		padding: 0.3rem 0.5rem 0.3rem 0.9rem;
		border-radius: calc(var(--radius) - 2px);
		border: 2px solid var(--tip);
		background: color-mix(in srgb, var(--tip) 14%, transparent);
		box-shadow: 0 0 22px color-mix(in srgb, var(--tip) 40%, transparent);
		animation: glow 1.6s ease-in-out infinite alternate;
	}
	.flag {
		font-family: var(--display);
		font-size: 1.55rem;
		font-weight: 900;
		letter-spacing: 0.04em;
		text-transform: uppercase;
		color: var(--tip);
		white-space: nowrap;
	}
	.know {
		font-size: 1.05rem;
		font-weight: 650;
		color: var(--text);
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.know b {
		font-size: 1.35rem;
		color: var(--tip);
	}
	.jump {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	.line {
		font-size: 0.98rem;
		font-weight: 600;
		color: var(--text);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.line b {
		font-size: 1.15rem;
	}
	.muted {
		color: var(--text-3);
	}
	.bonus {
		display: grid;
		justify-items: end;
		min-width: 10.5rem;
	}
	.pool {
		font-family: var(--display);
		font-size: 1.6rem;
		font-weight: 900;
		line-height: 1.05;
		color: var(--gold);
	}
	.pays {
		font-size: 0.78rem;
		font-weight: 700;
		color: var(--text-2);
		font-variant-numeric: tabular-nums;
	}
	.final {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		align-items: center;
		column-gap: 0.8rem;
		justify-self: end;
		min-width: 0;
		max-width: 46rem;
	}
	.final .label {
		grid-row: span 2;
		color: var(--gold);
		font-size: 0.8rem;
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		font-family: var(--display);
		font-size: 1.5rem;
		font-weight: 900;
		min-width: 0;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.how {
		font-size: 0.9rem;
		font-weight: 700;
		color: var(--text-2);
	}
	@keyframes glow {
		from {
			box-shadow: 0 0 10px color-mix(in srgb, var(--tip) 25%, transparent);
		}
		to {
			box-shadow: 0 0 28px color-mix(in srgb, var(--tip) 55%, transparent);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.tip {
			animation: none;
		}
	}
	/* A page column: the tip line may take two lines rather than lose its words. */
	@container po (max-width: 1450px) {
		.bar {
			gap: 0.8rem;
		}
		.since small {
			display: none;
		}
		.know {
			white-space: normal;
			line-height: 1.2;
		}
	}
	/* A phone: two rows, the tip or the last jump under the clock. */
	@container po (max-width: 760px) {
		.bar,
		.bar.over {
			grid-template-columns: auto minmax(0, 1fr) auto;
			gap: 0.4rem 0.8rem;
			padding: 0.45rem 0.6rem;
		}
		.title {
			min-width: 0;
		}
		.big {
			font-size: 1.4rem;
		}
		.px {
			font-size: 1.7rem;
		}
		.ref {
			grid-template-columns: auto;
		}
		.since {
			font-size: 0.75rem;
		}
		.since small {
			display: none;
		}
		.line {
			white-space: normal;
			line-height: 1.25;
		}
		.tip,
		.calm,
		.final {
			grid-column: 1 / -1;
			justify-self: stretch;
		}
		.tip {
			grid-template-columns: auto minmax(0, 1fr) auto;
		}
		.flag {
			font-size: 1.1rem;
		}
		.know {
			font-size: 0.9rem;
			white-space: normal;
		}
		.bonus {
			display: none;
		}
	}
</style>
