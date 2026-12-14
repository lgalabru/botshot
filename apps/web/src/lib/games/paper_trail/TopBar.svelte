<script lang="ts">
	// Across the top: which round, the warm-up and each round on a strip with the current one
	// filling, the countdown to the reveal, the insiders drawn, chosen and busted, the line and
	// its hold, the pot and the crowd. At the end the winner takes the clock's place.
	import Countdown from '../../show/Countdown.svelte';
	import type { PtPublic } from './types.ts';
	import { clockWord, countWord, credits, prob, secs, type StripSeg } from './view.ts';

	let {
		pub,
		strip,
		spanMs,
		running,
		rate,
		over,
		winner,
		compact = false
	}: {
		pub: PtPublic;
		strip: StripSeg[];
		spanMs: number;
		running: boolean;
		rate: number;
		over: boolean;
		winner: { name: string; headline: string } | null;
		/** A phone: the strip and the crowd go. */
		compact?: boolean;
	} = $props();

	const p = $derived(pub.clock.phase);
	const title = $derived(p === 'warmup' ? 'Warm-up' : over ? 'Final' : `Round ${pub.round}`);
	const k = $derived(pub.insiders.count);
	const dots = $derived(Array.from({ length: k }, (_, i) => (i < pub.insiders.busted ? 'busted' : i < pub.insiders.chosen ? 'chosen' : 'drawn')));
</script>

<header class={['bar', { over, compact }]}>
	<div class="title">
		<span class="eyebrow">Paper Trail</span>
		<span class="big">{title}</span>
		{#if !over && pub.round > 0}<span class="of num">/{pub.rounds}</span>{/if}
	</div>

	{#if !compact}
		<ol class="strip" aria-label="The warm-up and the rounds">
			{#each strip as s (s.key)}
				<li class={s.state} aria-current={s.state === 'now' ? 'step' : undefined}>
					<span class="fill" style:width="{s.fill * 100}%"></span>
					<span class="r">{s.label}</span>
				</li>
			{/each}
		</ol>
	{/if}

	{#if over}
		<div class="final">
			<span class="label">Winner</span>
			<span class="who">{winner?.name ?? 'Match over'}</span>
			{#if winner}<span class="how num">{winner.headline}</span>{/if}
		</div>
	{:else}
		<div class="clock">
			{#if pub.clock.ends_in_ms != null}
				<Countdown ms={pub.clock.ends_in_ms} total={spanMs} label={clockWord(p)} {running} {rate} size={compact ? 62 : 66} urgentBelow={p === 'trading' ? 15_000 : 0} />
			{/if}
		</div>
		<div class="insiders" aria-label="Insiders this round">
			<span class="label">{p === 'warmup' ? 'Insiders' : 'Insiders'}</span>
			{#if p === 'warmup'}
				<span class="words">drawn at round 1</span>
			{:else if k === 0}
				<span class="words">none drawn</span>
			{:else}
				<span class="dots" aria-hidden="true">
					{#each dots as d, i (i)}<i class={d}></i>{/each}
				</span>
				<span class="words num">{countWord(k).toLowerCase()} · {pub.insiders.chosen} chosen · <b class={{ hit: pub.insiders.busted > 0 }}>{pub.insiders.busted} busted</b></span>
			{/if}
		</div>
		<div class="line">
			<span class="label">The line</span>
			<span class="v num">{prob(pub.threshold)}</span>
			<span class="sub num">held {secs(pub.hold_ms)} = bust</span>
		</div>
	{/if}
	<div class="pot">
		<span class="label">Pot</span>
		<span class="v num">{credits(pub.crowd.pot, 0)}</span>
		{#if !compact}<span class="sub num">{pub.crowd.real} people · {pub.crowd.backfill} simulated</span>{/if}
	</div>
</header>

<style>
	.bar {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto auto auto auto;
		align-items: center;
		gap: 1.1rem;
		padding: 0.45rem 1rem;
		min-height: 4.9rem;
		border-radius: var(--radius);
		background: linear-gradient(90deg, color-mix(in srgb, var(--pt-ink) 16%, var(--stage-panel)), var(--stage-panel) 42%);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	.bar.over {
		grid-template-columns: auto minmax(0, 1fr) minmax(0, 30rem) auto;
		background: linear-gradient(90deg, color-mix(in srgb, var(--gold) 14%, var(--stage-panel)), var(--stage-panel) 45%);
	}
	.bar.compact {
		grid-template-columns: minmax(0, 1fr) auto;
		grid-template-areas: 'title clock' 'ins ins' 'line pot';
		gap: 0.35rem 0.8rem;
		padding: 0.5rem 0.7rem;
	}
	.bar.compact.over {
		grid-template-areas: 'title pot' 'final final';
	}
	.compact .title {
		grid-area: title;
	}
	.compact .clock {
		grid-area: clock;
		justify-self: end;
	}
	.compact .pot {
		grid-area: pot;
		justify-self: end;
		text-align: right;
	}
	.compact .insiders {
		grid-area: ins;
	}
	.compact .line {
		grid-area: line;
	}
	.compact .final {
		grid-area: final;
	}
	.title {
		display: grid;
		grid-template-columns: auto auto;
		align-items: baseline;
		column-gap: 0.35rem;
		min-width: 0;
	}
	.eyebrow,
	.label {
		font-size: 0.66rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	.eyebrow {
		grid-column: 1 / -1;
		color: var(--pt-ink);
	}
	.big {
		font-family: var(--display);
		font-size: 2.1rem;
		font-weight: 900;
		line-height: 1;
		letter-spacing: 0.02em;
		text-transform: uppercase;
		white-space: nowrap;
	}
	.compact .big {
		font-size: 1.6rem;
	}
	.of {
		font-size: 1rem;
		font-weight: 800;
		color: var(--text-3);
	}
	.strip {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		gap: 0.3rem;
		min-width: 0;
	}
	.strip li {
		position: relative;
		flex: 1 1 0;
		min-width: 0;
		padding: 0.55rem 0.5rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.strip li:first-child {
		flex: 0.7 1 0;
	}
	.strip li.now {
		border-color: var(--pt-ink);
	}
	.fill {
		position: absolute;
		inset: 0 auto 0 0;
		background: color-mix(in srgb, var(--pt-ink) 30%, transparent);
		transition: width 0.6s linear;
	}
	.done .fill {
		background: color-mix(in srgb, var(--text-3) 22%, transparent);
	}
	.r {
		position: relative;
		font-size: 0.78rem;
		font-weight: 800;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		display: block;
	}
	.later .r {
		color: var(--text-3);
	}
	.insiders,
	.line,
	.pot,
	.final {
		display: grid;
		gap: 0.15rem;
		min-width: 0;
	}
	.insiders .words {
		font-size: 0.86rem;
		font-weight: 700;
		color: var(--text-2);
		white-space: nowrap;
	}
	.insiders b {
		color: var(--text-2);
	}
	.insiders b.hit {
		color: var(--pt-red);
	}
	.dots {
		display: flex;
		gap: 0.3rem;
	}
	.dots i {
		width: 1rem;
		height: 1rem;
		border-radius: 50%;
		border: 2px solid var(--text-3);
	}
	.dots i.chosen {
		background: var(--pt-amber);
		border-color: var(--pt-amber);
	}
	.dots i.busted {
		background: var(--pt-red);
		border-color: var(--pt-red);
		box-shadow: 0 0 10px var(--pt-red);
	}
	.v {
		font-family: var(--display);
		font-size: 1.5rem;
		font-weight: 900;
		line-height: 1;
		white-space: nowrap;
	}
	.line .v {
		color: var(--pt-red);
	}
	.pot .v {
		color: var(--gold);
	}
	.sub {
		font-size: 0.72rem;
		color: var(--text-3);
		white-space: nowrap;
	}
	.final .who {
		font-family: var(--display);
		font-size: 1.6rem;
		font-weight: 900;
		color: var(--gold);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.final .how {
		font-size: 0.85rem;
		color: var(--text-2);
	}
	@media (prefers-reduced-motion: reduce) {
		.fill {
			transition: none;
		}
	}
</style>
