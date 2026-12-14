<script lang="ts">
	// Across the top: which half of the show is on, in big words; the match as four segments
	// (reveal, training, the lock, service) with the current one filling; the next tasting or the
	// pit window; the phase's countdown; the seal; the pool. When the match is over: the winner.
	import type { ModuleStageResult } from '../../api/types.ts';
	import Countdown from '../../show/Countdown.svelte';
	import { countdownText } from '../../show/format.ts';
	import TickNumber from '../../show/TickNumber.svelte';
	import type { SiPublic } from './types.ts';
	import { chips, short, type SiClock } from './view.ts';

	let {
		clock,
		pub,
		ticking,
		rate,
		result,
		seatName,
		tastingMs
	}: {
		clock: SiClock;
		pub: SiPublic;
		/** False when paused or over: nothing counts down. */
		ticking: boolean;
		rate: number;
		result: ModuleStageResult | null;
		seatName: (id: string | null) => string;
		tastingMs: number;
	} = $props();

	const over = $derived(clock.phase === 'over');
	const winner = $derived(result?.rows.find((r) => r.rank === 1) ?? null);
	const sub = $derived(
		clock.phase === 'training' || clock.phase === 'reveal' || clock.phase === 'buzzer'
			? clock.of
				? `tasting ${clock.k}/${clock.of}`
				: ''
			: clock.steps
				? `step ${clock.step.toLocaleString('en-US')}/${clock.steps.toLocaleString('en-US')}`
				: ''
	);
	// Short: the ring has room for one word.
	const phaseWord: Record<string, string> = { reveal: 'left', training: 'left', buzzer: 'left', service: 'left' };
	const seal = $derived(pub.card?.commit ?? '');
</script>

<header class={['bar', clock.phase]}>
	<div class="title">
		<span class="eyebrow">Secret Ingredient</span>
		<span class="big">{clock.title}</span>
		{#if sub && !over}<span class="sub num">{sub}</span>{/if}
	</div>

	<ol class="strip" aria-label="The match: reveal, training, the lock, service">
		{#each clock.segments as seg (seg.key)}
			<li class={[seg.key, { now: seg.now && !over, done: seg.done >= 1 || over }]} style:flex-grow={Math.max(seg.share, 0.07)}>
				<span class="fill" style:width="{(over ? 1 : seg.done) * 100}%"></span>
				<span class="lbl">{seg.label}</span>
			</li>
		{/each}
	</ol>

	{#if over}
		<div class="final">
			<span class="label">Winner</span>
			<span class="who">{winner ? seatName(winner.seat_id) : 'Match over'}</span>
			{#if winner}<span class="how num">{winner.headline}</span>{/if}
		</div>
	{:else}
		{#if clock.phase === 'training' || clock.phase === 'reveal'}
			<div class="side">
				<span class="label">Next tasting</span>
				{#if clock.nextTastingMs != null}
					<Countdown ms={clock.nextTastingMs} total={tastingMs} label={`#${clock.k + 1}`} running={ticking} {rate} size={54} urgentBelow={3000} />
				{:else}
					<span class="word">{clock.phase === 'reveal' ? 'after the reveal' : 'at the buzzer'}</span>
				{/if}
			</div>
		{:else if clock.phase === 'service' || clock.phase === 'buzzer'}
			<div class={['side', 'pitwin', { open: pub.pit.open }]}>
				<span class="label">Pit window</span>
				{#if pub.pit.open && pub.pit.closes_in_ms != null}
					<span class="word num"><b>open</b> · closes {countdownText(pub.pit.closes_in_ms)}</span>
				{:else if pub.pit.opens_in_ms != null}
					<span class="word num">opens in {countdownText(pub.pit.opens_in_ms)}</span>
				{:else}
					<span class="word">{clock.phase === 'buzzer' ? 'opens in service' : 'closed'}</span>
				{/if}
			</div>
		{/if}
		<div class="clock">
			{#if clock.endsInMs != null}
				<Countdown ms={clock.endsInMs} total={clock.spanMs} label={phaseWord[clock.phase] ?? ''} running={ticking} {rate} size={70} urgentBelow={clock.phase === 'training' ? 10_000 : 0} />
			{/if}
		</div>
	{/if}

	<div class="facts">
		<span class={['seal', { opened: over }]} title={seal}>
			<span class="label">{over ? 'Opened' : 'Sealed'}</span>
			<code class="num">{seal ? `${short(seal, 6)}…` : '—'}</code>
		</span>
		<span class="pool">
			<span class="label">Pool</span>
			<b class="num"><TickNumber value={pub.crowd.pool} format={chips} /></b>
		</span>
	</div>
</header>

<style>
	.bar {
		--tone: var(--si-kitchen);
		display: grid;
		grid-template-columns: minmax(11rem, auto) minmax(0, 1fr) auto auto auto;
		align-items: center;
		gap: 1rem;
		padding: 0.45rem 0.9rem;
		min-height: 5.2rem;
		border-radius: var(--radius);
		background: linear-gradient(90deg, color-mix(in srgb, var(--tone) 22%, var(--stage-panel)), var(--stage-panel) 45%);
		border: 1px solid color-mix(in srgb, var(--tone) 40%, var(--stage-line));
	}
	.bar.service,
	.bar.buzzer {
		--tone: var(--si-service);
	}
	.bar.buzzer {
		--tone: var(--gold);
	}
	.bar.over {
		--tone: var(--gold);
		grid-template-columns: minmax(11rem, auto) minmax(0, 1fr) minmax(0, 30rem) auto;
	}
	.title {
		display: grid;
		grid-template-columns: auto auto;
		align-items: baseline;
		column-gap: 0.55rem;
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
		color: var(--tone);
	}
	.big {
		font-family: var(--display);
		font-size: 2.3rem;
		font-weight: 900;
		line-height: 1;
		letter-spacing: 0.02em;
		text-transform: uppercase;
		white-space: nowrap;
	}
	.sub {
		font-size: 0.95rem;
		font-weight: 800;
		color: var(--text-2);
		white-space: nowrap;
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
		flex-basis: auto;
		/* Every label whole: a short phase still names itself. */
		min-width: max-content;
		padding: 0.55rem 0.55rem 0.45rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.fill {
		position: absolute;
		inset: 0 auto 0 0;
		background: color-mix(in srgb, var(--tone) 34%, transparent);
		transition: width 0.5s linear;
	}
	.done .fill {
		background: color-mix(in srgb, var(--text-3) 18%, transparent);
	}
	.now {
		border-color: var(--tone);
		box-shadow:
			0 0 0 1px var(--tone),
			0 0 16px color-mix(in srgb, var(--tone) 35%, transparent);
	}
	.lbl {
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
	.done .lbl {
		color: var(--text-3);
	}
	.side {
		display: grid;
		justify-items: center;
		gap: 0.15rem;
		min-width: 6rem;
	}
	.pitwin {
		justify-items: start;
		min-width: 11rem;
		padding: 0.35rem 0.7rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--stage-line);
		background: var(--surface-2);
	}
	.pitwin.open {
		border-color: color-mix(in srgb, var(--gold) 60%, transparent);
		background: color-mix(in srgb, var(--gold) 12%, transparent);
	}
	.word {
		font-size: 0.95rem;
		font-weight: 750;
		color: var(--text-2);
		white-space: nowrap;
	}
	.pitwin.open .word b {
		color: var(--gold);
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}
	.clock {
		width: 70px;
		height: 70px;
	}
	.facts {
		display: grid;
		gap: 0.25rem;
		justify-items: end;
		min-width: 7.5rem;
	}
	.facts > span {
		display: flex;
		align-items: baseline;
		gap: 0.45rem;
	}
	.seal code {
		font-size: 0.9rem;
		font-weight: 700;
		color: var(--text);
		background: none;
		padding: 0;
	}
	.seal.opened code {
		color: var(--gold);
	}
	.pool b {
		font-family: var(--display);
		font-size: 1.4rem;
		font-weight: 900;
		color: var(--gold);
	}
	.final {
		display: grid;
		min-width: 0;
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
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	@container si (max-width: 1100px) {
		.bar,
		.bar.over {
			grid-template-columns: minmax(0, 1fr) auto auto;
			row-gap: 0.5rem;
		}
		.strip {
			grid-column: 1 / -1;
			grid-row: 2;
		}
		.facts {
			display: none;
		}
		.final {
			grid-column: 1 / -1;
		}
	}
	@container si (max-width: 560px) {
		.bar,
		.bar.over {
			grid-template-columns: minmax(0, 1fr) auto;
			padding: 0.5rem;
			gap: 0.5rem;
		}
		.big {
			font-size: 1.55rem;
		}
		.side {
			grid-column: 1 / -1;
			grid-row: 3;
			justify-items: start;
			grid-template-columns: auto auto;
			align-items: center;
			gap: 0.6rem;
		}
		.strip li {
			min-width: 2.6rem;
			flex-basis: 0;
			padding: 0.4rem 0.3rem;
		}
		.lbl {
			font-size: 0.66rem;
		}
	}
</style>
