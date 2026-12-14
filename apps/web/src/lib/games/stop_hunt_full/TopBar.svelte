<script lang="ts">
	// Across the top: the round and which match is on screen, the bout's clock with its progress,
	// and the side every Trader started on. The clock runs between updates at the replay's rate.
	import { countdownText } from '../../show/format.ts';
	import type { HuntPublic } from './types.ts';
	import type { BoutClock } from './view.ts';

	let {
		pub,
		clock,
		leftMs,
		matchNo,
		matchCount,
		over,
		paused = false
	}: {
		pub: HuntPublic;
		clock: BoutClock;
		/** The clock's time left, already run forward between updates. */
		leftMs: number | null;
		matchNo: number | null;
		matchCount: number;
		over: boolean;
		paused?: boolean;
	} = $props();

	const urgent = $derived(clock.phase === 'bout' && leftMs != null && leftMs < 15000 && !over);
	const path = $derived(pub.path_last);
</script>

<header class={['top', { over }]}>
	<div class="title">
		<div class="eyebrow"><span class="game">{'Stop Hunt · '}</span>{pub.round_label}</div>
		<div class="what">
			{#if matchNo != null && matchCount > 0}
				Match {matchNo} <span class="of">of {matchCount}</span>
				{#if pub.featured.by === 'organizer' && !over}<span class="pin">chosen by the organizer</span>{/if}
			{:else}
				{pub.round_label}
			{/if}
		</div>
	</div>

	<div class={['clock', { urgent }]}>
		<span class="cl">{paused ? 'Paused' : clock.label}</span>
		<span class="ct num">{leftMs != null && !over ? countdownText(leftMs) : over ? 'Done' : '—'}</span>
		<span class="prog" aria-label="Bout {Math.round(clock.done * 100)} % done"><i style:width="{clock.done * 100}%"></i></span>
		<span class="steps num">{clock.phase === 'picks' ? `${pub.bout_steps} steps` : `step ${pub.step} / ${pub.bout_steps}`}</span>
	</div>

	<div class="right">
		<span class={['side', pub.start_side]}>All start {pub.start_side}</span>
		{#if path && clock.phase === 'bout' && !over}
			<span class={['path', path.kind]} title={path.text}>{path.text}</span>
		{/if}
	</div>
</header>

<style>
	.top {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
		align-items: center;
		gap: 1rem;
		padding: 0.5rem 0.9rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	.title {
		min-width: 0;
	}
	.eyebrow {
		font-size: 0.72rem;
		font-weight: 900;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--bad);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.what {
		font-size: 1.45rem;
		font-weight: 900;
		line-height: 1.15;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.of {
		color: var(--text-3);
		font-weight: 700;
	}
	.pin {
		margin-left: 0.6rem;
		font-size: 0.72rem;
		font-weight: 700;
		color: var(--info);
		vertical-align: middle;
	}
	.clock {
		display: grid;
		grid-template-columns: auto auto;
		grid-template-areas: 'cl ct' 'prog prog' 'steps steps';
		align-items: baseline;
		column-gap: 0.8rem;
		row-gap: 0.2rem;
		justify-items: center;
		min-width: 15rem;
	}
	.cl {
		grid-area: cl;
		font-size: 0.72rem;
		font-weight: 900;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-3);
		justify-self: end;
	}
	.ct {
		grid-area: ct;
		font-size: 2rem;
		font-weight: 900;
		line-height: 1;
		font-variant-numeric: tabular-nums;
		justify-self: start;
		min-width: 4.6ch;
	}
	.urgent .ct {
		color: var(--bad);
	}
	.prog {
		grid-area: prog;
		width: 100%;
		height: 0.35rem;
		border-radius: 99px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.prog i {
		display: block;
		height: 100%;
		background: var(--bad);
		transition: width 0.4s linear;
	}
	.over .prog i {
		background: var(--text-3);
	}
	.steps {
		grid-area: steps;
		font-size: 0.68rem;
		color: var(--text-3);
		font-variant-numeric: tabular-nums;
	}
	.right {
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		gap: 0.25rem;
		min-width: 0;
	}
	.side {
		padding: 0.15rem 0.6rem;
		border-radius: 5px;
		font-size: 0.8rem;
		font-weight: 900;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		background: color-mix(in srgb, var(--good) 18%, transparent);
		color: var(--good);
		white-space: nowrap;
	}
	.side.short {
		background: color-mix(in srgb, var(--bad) 18%, transparent);
		color: var(--bad);
	}
	.path {
		max-width: 100%;
		font-size: 0.78rem;
		font-weight: 700;
		color: var(--warn);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	@media (prefers-reduced-motion: reduce) {
		.prog i {
			transition: none;
		}
	}
	@container hunt (max-width: 760px) {
		.top {
			grid-template-columns: minmax(0, 1fr) auto;
			gap: 0.5rem;
			padding: 0.45rem 0.6rem;
		}
		.right {
			grid-column: 1 / -1;
			flex-direction: row;
			justify-content: space-between;
		}
		.clock {
			min-width: 0;
		}
		.what {
			font-size: 1.1rem;
		}
		.ct {
			font-size: 1.5rem;
		}
		/* The game's name is on the page already; the round is what a phone needs. */
		.eyebrow {
			white-space: normal;
			letter-spacing: 0.1em;
		}
		.eyebrow .game {
			display: none;
		}
	}
</style>
