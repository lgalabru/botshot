<script lang="ts">
	// Across the top: which ring of seven, each ring's cap on the strip with the current one filling
	// as it plays and the drop window marked inside it; the cap now and next; the countdown to the
	// end of the phase and to the drop window closing; and how many go at the cut.
	import type { ModuleStageResult } from '../../api/types.ts';
	import Countdown from '../../show/Countdown.svelte';
	import { CAPS } from './types.ts';
	import { goesWords, kib, type RingClock } from './view.ts';

	let {
		clock,
		ticking,
		rate,
		over,
		cap,
		result,
		seatName
	}: {
		clock: RingClock;
		/** False when paused or over: nothing counts down. */
		ticking: boolean;
		rate: number;
		over: boolean;
		cap: number;
		result: ModuleStageResult | null;
		seatName: (id: string | null) => string;
	} = $props();

	const winner = $derived(result?.rows.find((r) => r.rank === 1) ?? null);
	const phaseWord: Record<string, string> = { ring: 'ring', cut: 'cut', swap: 'swap', warmup: 'start' };
	const segState = (ring: number) => {
		if (over || ring < clock.ring || (ring === clock.ring && clock.phase !== 'ring')) return 'done';
		if (ring === clock.ring || (clock.phase === 'swap' && ring === clock.ring + 1) || (clock.phase === 'warmup' && ring === 1)) return 'now';
		return 'later';
	};
</script>

<header class={['bar', { over }]}>
	<div class="title">
		<span class="eyebrow">The Squeeze</span>
		<span class="big">{clock.title}</span>
		{#if !over && clock.ring > 0}<span class="of num">{clock.ring}/{clock.rings}</span>{/if}
	</div>

	<ol class="strip" aria-label="Rings and their caps">
		{#each CAPS as bytes, i (i)}
			{@const ring = i + 1}
			{@const st = segState(ring)}
			<li class={st} aria-current={st === 'now' ? 'step' : undefined}>
				<span class="fill" style:width={st === 'now' ? `${clock.progress * 100}%` : st === 'done' ? '100%' : '0%'}></span>
				{#if st === 'now' && clock.phase === 'ring'}<span class="window" style:left="{clock.dropClose * 100}%" title="Drops close here"></span>{/if}
				<span class="r">R{ring}</span>
				<span class="k num">{kib(bytes).replace(' KiB', 'K')}</span>
			</li>
		{/each}
	</ol>

	<div class="cap" aria-label="Model size cap">
		<span class="label">Cap</span>
		<span class="size num">{kib(cap)}</span>
		{#if clock.nextCap && !over}<span class="next num">next {kib(clock.nextCap)}</span>{:else if over}<span class="next">the smallest</span>{/if}
	</div>

	{#if over}
		<div class="final">
			<span class="label">Final</span>
			<span class="who">{winner ? seatName(winner.seat_id) : 'Match over'}</span>
			{#if winner}<span class="how">{winner.headline}</span>{/if}
		</div>
	{:else}
		<div class="clocks">
			<div class="clock">
				{#if clock.endsInMs != null}
					<Countdown ms={clock.endsInMs} total={clock.spanMs} label={phaseWord[clock.phase] ?? ''} running={ticking} {rate} size={70} urgentBelow={clock.phase === 'ring' ? 10_000 : 0} />
				{/if}
			</div>
			<div class={['drops', { shut: !clock.dropOpen }]}>
				<span class="label">Drops</span>
				{#if clock.dropOpen && clock.dropClosesInMs != null}
					<Countdown ms={clock.dropClosesInMs} total={clock.spanMs * clock.dropClose} label="close" running={ticking} {rate} size={52} urgentBelow={5000} />
				{:else}
					<span class="shut-word">{clock.phase === 'ring' && clock.ring >= clock.rings ? 'none in ring 7' : 'closed'}</span>
				{/if}
			</div>
		</div>
		<div class={['goes', { none: clock.cuts === 0 && clock.phase !== 'cut' }]}>
			<span class="n num">{clock.cuts}</span>
			<span class="words">
				<b>{clock.cutsWord}</b>
				<small class="num">{clock.phase === 'cut' ? `${clock.live} left` : clock.phase === 'swap' ? `next ring · ${clock.live} → ${clock.live - clock.cuts}` : clock.cuts ? `${clock.live} → ${clock.live - clock.cuts} left` : `${clock.live} playing`}</small>
			</span>
		</div>
	{/if}
	<span class="visually-hidden">{goesWords(clock.cuts)} at the end of this ring.</span>
</header>

<style>
	.bar {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto auto auto;
		align-items: center;
		gap: 1rem;
		padding: 0.5rem 0.9rem;
		min-height: 5.2rem;
		border-radius: var(--radius);
		background: linear-gradient(90deg, color-mix(in srgb, var(--danger) 12%, var(--stage-panel)), var(--stage-panel) 40%);
		border: 1px solid var(--stage-line);
	}
	.bar.over {
		grid-template-columns: auto minmax(0, 1fr) auto minmax(0, 26rem);
		background: linear-gradient(90deg, color-mix(in srgb, var(--gold) 14%, var(--stage-panel)), var(--stage-panel) 45%);
	}
	.title {
		display: grid;
		grid-template-columns: auto auto;
		align-items: baseline;
		column-gap: 0.5rem;
		min-width: 9.5rem;
	}
	.eyebrow,
	.label {
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.eyebrow {
		grid-column: 1 / -1;
		color: var(--danger);
	}
	.big {
		font-family: var(--display);
		font-size: 2.2rem;
		font-weight: 900;
		line-height: 1;
		letter-spacing: 0.02em;
		text-transform: uppercase;
		white-space: nowrap;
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
		display: grid;
		grid-template-columns: repeat(7, minmax(0, 1fr));
		gap: 0.3rem;
		min-width: 0;
	}
	.strip li {
		position: relative;
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.25rem;
		padding: 0.55rem 0.5rem 0.45rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		border: 1px solid var(--stage-line);
		overflow: hidden;
		min-width: 0;
	}
	.fill {
		position: absolute;
		inset: 0 auto 0 0;
		background: color-mix(in srgb, var(--danger) 30%, transparent);
		transition: width 0.4s linear;
	}
	.done .fill {
		background: color-mix(in srgb, var(--text-3) 18%, transparent);
	}
	.now {
		border-color: var(--danger);
		box-shadow: 0 0 0 1px var(--danger), 0 0 18px color-mix(in srgb, var(--danger) 35%, transparent);
	}
	.window {
		position: absolute;
		top: 0;
		bottom: 0;
		width: 0;
		border-left: 2px dashed var(--line);
	}
	.r,
	.k {
		position: relative;
		font-weight: 800;
		white-space: nowrap;
	}
	.r {
		font-size: 0.7rem;
		color: var(--text-3);
		letter-spacing: 0.06em;
	}
	.k {
		font-size: 1rem;
	}
	.done .k,
	.done .r {
		color: var(--text-3);
	}
	.done .k {
		text-decoration: line-through;
		text-decoration-color: color-mix(in srgb, var(--danger) 70%, transparent);
	}
	.now .k {
		color: #fff;
	}
	.cap {
		display: grid;
		justify-items: start;
		padding: 0 0.4rem;
		min-width: 8.5rem;
	}
	.cap .size {
		font-family: var(--display);
		font-size: 2rem;
		font-weight: 900;
		line-height: 1.05;
		color: var(--danger);
		white-space: nowrap;
	}
	.cap .next {
		font-size: 0.8rem;
		font-weight: 700;
		color: var(--text-2);
	}
	.clocks {
		display: flex;
		align-items: center;
		gap: 0.8rem;
	}
	.clock {
		width: 70px;
		height: 70px;
	}
	.drops {
		display: grid;
		justify-items: center;
		gap: 0.1rem;
		min-width: 4.6rem;
	}
	.shut-word {
		font-size: 0.85rem;
		font-weight: 750;
		color: var(--text-3);
		padding: 0.6rem 0;
		white-space: nowrap;
	}
	.goes {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.35rem 0.8rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--danger) 16%, transparent);
		border: 1px solid color-mix(in srgb, var(--danger) 55%, transparent);
		min-width: 9rem;
	}
	.goes.none {
		background: color-mix(in srgb, var(--safe) 12%, transparent);
		border-color: color-mix(in srgb, var(--safe) 45%, transparent);
	}
	.goes .n {
		font-family: var(--display);
		font-size: 2.4rem;
		font-weight: 900;
		line-height: 1;
		color: var(--danger);
	}
	.goes.none .n {
		color: var(--safe);
	}
	.words {
		display: grid;
	}
	.words b {
		font-size: 1.05rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
	}
	.words small {
		font-size: 0.78rem;
		color: var(--text-2);
		white-space: nowrap;
	}
	.final {
		display: grid;
		min-width: 0;
	}
	.final .who {
		font-family: var(--display);
		font-size: 1.5rem;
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
	@container sq (max-width: 1400px) {
		.strip .r {
			display: none;
		}
	}
	@container sq (max-width: 1100px) {
		.bar {
			grid-template-columns: auto minmax(0, 1fr) auto;
			row-gap: 0.5rem;
		}
		.strip {
			grid-column: 1 / -1;
			grid-row: 2;
		}
		.goes {
			min-width: 0;
		}
	}
	@container sq (max-width: 700px) {
		.bar,
		.bar.over {
			grid-template-columns: minmax(0, 1fr) auto;
			gap: 0.5rem;
			padding: 0.5rem;
		}
		.big {
			font-size: 1.6rem;
		}
		.strip {
			grid-column: 1 / -1;
		}
		.strip li {
			padding: 0.4rem 0.25rem;
			justify-content: center;
		}
		.r {
			display: none;
		}
		.k {
			font-size: 0.8rem;
		}
		.cap {
			justify-items: end;
			min-width: 0;
		}
		.cap .size {
			font-size: 1.5rem;
		}
		.clocks {
			justify-self: start;
		}
		.final {
			grid-column: 1 / -1;
		}
	}
</style>
