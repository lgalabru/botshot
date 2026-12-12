<script lang="ts">
	// The price of thinking, always in view: the level and its multiplier, a bar that fills
	// towards the next doubling with the time left, the desk fee now and next, the model prices,
	// how many agents are still running, and the clock to the bell. When the level goes up the
	// block flares once.
	import { prefersReducedMotion } from 'svelte/motion';
	import Countdown from '../../show/Countdown.svelte';
	import { countdownText } from '../../show/format.ts';
	import { TIERS } from './types.ts';
	import { rate, TIER_COLOR, TIER_LETTER, type LevelClock } from './view.ts';

	let {
		level,
		prices,
		running,
		total,
		bellMs,
		ticking = true,
		speed = 1,
		over = false,
		broadcast = false
	}: {
		level: LevelClock;
		prices: Record<'small' | 'medium' | 'large', { in: number; out: number }>;
		running: number;
		total: number;
		bellMs: number | null;
		ticking?: boolean;
		speed?: number;
		over?: boolean;
		broadcast?: boolean;
	} = $props();

	// The level block flares when the level goes up, not when the view first opens.
	// svelte-ignore state_referenced_locally
	const firstLevel = level.n;
	const fmtPrice = (n: number) => (n >= 1000 ? `${Math.round(n / 100) / 10}k` : rate(n));
</script>

<header class={['bar', { over }]}>
	{#key prefersReducedMotion.current ? 0 : level.n}
		<div class={['level', { flare: level.n !== firstLevel }]} aria-label="Level {level.n}, every price times {level.mult}">
			<span class="k">Level</span>
			<span class="n num">{level.n}</span>
			<span class="mult num">×{level.mult}</span>
		</div>
	{/key}

	<div class="next" aria-label={level.nextInMs == null ? 'No more levels before the bell' : `Prices double to ×${level.nextMult} in ${countdownText(level.nextInMs)}`}>
		<div class="next-top">
			{#if over}
				<span class="k">Final level</span>
			{:else if level.nextInMs == null}
				<span class="k">Last level: the bell comes first</span>
			{:else}
				<span class="k">Next: ×{level.nextMult} in</span>
				<span class={['t', 'num', { soon: level.nextInMs <= 10_000 }]}>{countdownText(level.nextInMs)}</span>
			{/if}
		</div>
		<div class="track"><i style:width="{level.progress * 100}%" class={{ soon: level.nextInMs != null && level.nextInMs <= 10_000 }}></i></div>
	</div>

	<div class="fee" aria-label="Desk fee {rate(level.deskFee)} credits a second">
		<span class="k">Desk fee</span>
		<span class="v num">{rate(level.deskFee)}<small>/s</small></span>
		{#if level.nextDeskFee != null}<span class="then num">then {rate(level.nextDeskFee)}/s</span>{/if}
	</div>

	<div class="prices" aria-label="Model prices per 1,000 tokens, in and out">
		<span class="k">Thinking · per 1k tokens in / out</span>
		<span class="tiers">
			{#each TIERS as t (t)}
				<span class="tier" style:--t={TIER_COLOR[t]}><b>{TIER_LETTER[t]}</b><span class="num">{fmtPrice(prices[t].in)}/{fmtPrice(prices[t].out)}</span></span>
			{/each}
		</span>
	</div>

	<div class="alive" aria-label="{running} of {total} agents still running">
		<span class="k">Running</span>
		<span class="v num">{running}<small>/{total}</small></span>
	</div>

	{#if over}
		<div class="final" style:--size="{broadcast ? 84 : 72}px"><span>Final</span></div>
	{:else}
		<Countdown ms={bellMs} label="bell" size={broadcast ? 84 : 72} running={ticking} rate={speed} urgentBelow={30_000} />
	{/if}
</header>

<style>
	.bar {
		display: grid;
		grid-template-columns: auto minmax(11rem, 1.1fr) auto auto auto auto;
		align-items: center;
		gap: 1.1rem;
		padding: 0.5rem 0.9rem;
		background: linear-gradient(90deg, color-mix(in srgb, #ff6a3d 16%, var(--stage-panel)), var(--stage-panel) 55%);
		border: 1px solid var(--stage-line);
		border-radius: var(--radius);
	}
	.k {
		display: block;
		font-size: 0.64rem;
		font-weight: 800;
		letter-spacing: 0.13em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	.level {
		display: grid;
		grid-template-columns: auto auto;
		grid-template-rows: auto auto;
		column-gap: 0.5rem;
		align-items: end;
		line-height: 1;
		border-radius: 10px;
		padding: 0.25rem 0.5rem;
	}
	.level .k {
		grid-column: 1 / span 2;
		margin-bottom: 0.2rem;
	}
	.level.flare {
		animation: flare 1.6s ease-out;
	}
	.n {
		font-family: var(--display);
		font-weight: 900;
		font-size: 2.6rem;
	}
	.mult {
		font-family: var(--display);
		font-weight: 900;
		font-size: 1.6rem;
		color: #ff7a45;
		padding-bottom: 0.15rem;
	}
	.next {
		display: grid;
		gap: 0.35rem;
		min-width: 0;
	}
	.next-top {
		display: flex;
		flex-wrap: wrap;
		column-gap: 0.5rem;
		align-items: baseline;
		gap: 0.5rem;
	}
	.t {
		font-family: var(--display);
		font-weight: 850;
		font-size: 1.35rem;
		line-height: 1;
	}
	.t.soon {
		color: var(--live);
	}
	.track {
		height: 0.55rem;
		border-radius: 999px;
		background: color-mix(in srgb, var(--text) 10%, transparent);
		overflow: hidden;
	}
	.track i {
		display: block;
		height: 100%;
		border-radius: inherit;
		background: linear-gradient(90deg, #f2c037, #ff6a3d);
		transition: width 1s linear;
	}
	.track i.soon {
		animation: blink 1s ease-in-out infinite;
	}
	.fee,
	.alive {
		display: grid;
		gap: 0.15rem;
		line-height: 1;
	}
	.fee .v,
	.alive .v {
		font-family: var(--display);
		font-weight: 850;
		font-size: 1.7rem;
	}
	.fee .v {
		color: #ff7a45;
	}
	small {
		font-size: 0.55em;
		color: var(--text-3);
		margin-left: 0.1em;
	}
	.then {
		font-size: 0.7rem;
		color: var(--text-3);
	}
	.prices {
		display: grid;
		gap: 0.3rem;
	}
	.tiers {
		display: flex;
		gap: 0.4rem;
	}
	.tier {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		padding: 0.15rem 0.45rem;
		border-radius: 6px;
		border: 1px solid color-mix(in srgb, var(--t) 45%, transparent);
		background: color-mix(in srgb, var(--t) 10%, transparent);
		font-size: 0.85rem;
		font-weight: 700;
		white-space: nowrap;
	}
	.tier b {
		color: var(--t);
		font-weight: 900;
	}
	.final {
		width: var(--size);
		height: var(--size);
		display: grid;
		place-items: center;
		border-radius: 50%;
		border: 3px solid var(--gold);
		color: var(--gold);
		font-weight: 900;
		font-size: 0.85rem;
		letter-spacing: 0.14em;
		text-transform: uppercase;
	}
	.over .track i {
		background: var(--text-3);
	}
	@keyframes flare {
		0% {
			background: color-mix(in srgb, #ff6a3d 55%, transparent);
			box-shadow: 0 0 30px color-mix(in srgb, #ff6a3d 70%, transparent);
			transform: scale(1.12);
		}
		100% {
			background: transparent;
			box-shadow: none;
			transform: none;
		}
	}
	@keyframes blink {
		50% {
			opacity: 0.55;
		}
	}
	@media (max-width: 1100px) {
		.bar {
			grid-template-columns: auto minmax(9rem, 1fr) auto auto;
		}
		.prices,
		.alive {
			display: none;
		}
	}
	@media (max-width: 640px) {
		.bar {
			grid-template-columns: auto minmax(0, 1fr) auto;
			gap: 0.6rem;
		}
		.fee {
			display: none;
		}
		.n {
			font-size: 2rem;
		}
		.t {
			font-size: 1.1rem;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.level,
		.track i.soon {
			animation: none;
		}
		.track i {
			transition: none;
		}
	}
</style>
