<script lang="ts">
	// The stage: the launch's first minutes as candles with volume, the cut, and the question drawn
	// across the hour still to come (the ×2 and ×0.5 lines and the zones beyond them). In playback
	// the hour runs on between the lines; a drained pool drops to the floor and says so. Beneath,
	// the trades before the cut as a short fact sheet: plain facts, never advice.
	import CandleChart, { type ChartLevel, type ChartZone } from '../../show/CandleChart.svelte';
	import type { Answer, Hand, Payout, Phase, Split } from './types.ts';
	import { ANSWER_COLORS, ANSWER_WORDS, answerFor, countWord, drainWords, factSheet, ratioText, walletLine, type ChartModel } from './view.ts';

	let {
		hand,
		chart,
		phase,
		prior,
		payout,
		played = 0
	}: {
		hand: Hand | null;
		chart: ChartModel | null;
		phase: Phase;
		prior: Split;
		/** The settled hand, from the payout on; null before. */
		payout: Payout | null;
		/** Hands already played, so the empty state can tell a break from the start. */
		played?: number;
	} = $props();

	const showAfter = $derived(phase === 'playback' || phase === 'payout' || phase === 'break');
	const facts = $derived(hand ? factSheet(hand) : []);
	const wallet = $derived(hand ? walletLine(hand.flow) : null);
	const lastMin = $derived(chart && chart.after.length ? chart.after[chart.after.length - 1].x - chart.cut : null);

	const levels = $derived.by((): ChartLevel[] => {
		if (!chart) return [];
		return [
			{ y: chart.pCut * 2, label: '×2 doubled', color: ANSWER_COLORS.up, from: chart.cut },
			{ y: chart.pCut, label: '×1 at the cut', color: 'var(--text-3)', from: chart.cut, solid: true },
			{ y: chart.pCut * 0.5, label: '×0.5 halved', color: ANSWER_COLORS.down, from: chart.cut }
		];
	});
	const zones = $derived.by((): ChartZone[] => {
		if (!chart) return [];
		const win = payout && !payout.returned ? payout.answer : null;
		const a = (x: Answer) => (win === x ? 26 : win ? 5 : 9);
		const z = (x: Answer, y1: number, y2: number): ChartZone => ({
			y1,
			y2,
			from: chart.cut,
			color: `color-mix(in srgb, ${ANSWER_COLORS[x]} ${x === 'between' ? a(x) - 4 : a(x)}%, transparent)`,
			label: `${ANSWER_WORDS[x].title} · bank ${prior[x]} %`,
			labelColor: ANSWER_COLORS[x]
		});
		return [z('up', chart.pCut * 2, chart.domain[1]), z('between', chart.pCut * 0.5, chart.pCut * 2), z('down', chart.domain[0], chart.pCut * 0.5)];
	});
	const xTicks = $derived.by(() => {
		if (!chart) return [];
		const out: { x: number; label: string }[] = [{ x: 0, label: 'launch' }];
		const step = chart.cut > 9 ? 4 : 3;
		for (let m = step; m < chart.cut - 1; m += step) out.push({ x: m, label: `${m} min` });
		for (const m of [15, 30, 45]) out.push({ x: chart.cut + m, label: `+${m}` });
		out.push({ x: chart.end - 2, label: '+1 h' });
		return out;
	});
	const now = $derived.by(() => {
		if (!chart || !showAfter || !chart.after.length || chart.nowRatio == null) return null;
		const b = chart.after[chart.after.length - 1];
		const r = chart.nowRatio;
		return { x: b.x, y: Math.max(b.c, chart.domain[0]), label: r <= 0 ? '×0' : ratioText(r), color: ANSWER_COLORS[answerFor(r)] };
	});
	const stamp = $derived.by(() => {
		if (!chart || !showAfter) return null;
		if (chart.drainedAt != null) return { text: drainWords(chart.drainedAt), color: 'var(--down)' };
		// A plain answer is already in the headline and the lit zone; a stamp would only cover the line.
		return null;
	});
	const kicker = $derived.by(() => {
		if (!hand) return played ? 'Between hands' : 'Waiting for the first launch';
		if (phase === 'playback' && lastMin != null) return `The hour after the cut · +${lastMin} min`;
		if ((phase === 'payout' || phase === 'break') && payout)
			return chart?.drainedAt != null ? `An hour after the cut · counts as ${ANSWER_WORDS.down.title.toLowerCase()}` : 'An hour after the cut';
		return `A launch, ${countWord(hand.shown_min)} minutes in`;
	});
	const headline = $derived.by(() => {
		if (!hand) return played ? 'Next launch on the way' : 'Where was the price an hour later?';
		if ((phase === 'payout' || phase === 'break') && payout && chart) {
			if (chart.drainedAt != null) return drainWords(chart.drainedAt);
			return `${chart.nowRatio != null ? ratioText(chart.nowRatio) : ''} · ${ANSWER_WORDS[payout.answer].title.toLowerCase()}`;
		}
		return 'Where was the price an hour later?';
	});
</script>

<section class={['card', phase]} aria-label="The launch">
	<header>
		<div class="hl">
			<span class="kicker">{kicker}</span>
			<h2>{headline}</h2>
		</div>
		{#if chart}
			<div class="since">
				<span class="label">Since its first trade</span>
				<span class="sv num">{ratioText(chart.sinceLaunch)}</span>
			</div>
		{/if}
	</header>

	<div class="plot">
		{#if chart}
			<CandleChart
				bars={chart.launch}
				after={showAfter ? chart.after : []}
				xDomain={[0, chart.end]}
				xBreak={{ at: chart.cut, share: 0.55 }}
				yDomain={chart.domain}
				{levels}
				{zones}
				flags={[{ x: chart.cut, label: 'cut', color: '#f0b44c' }]}
				{xTicks}
				{now}
				{stamp}
				afterColor="#c9d6ff"
				label="The launch's price, minute by minute, up to the cut{showAfter ? ', then the hour after' : ''}"
			/>
		{:else}
			<div class="empty">
				{#if played}
					<p>Hand {played} is settled. The next launch is being dealt.</p>
				{:else}
					<p>Each hand is the first minutes of a real launch, names removed.</p>
				{/if}
				<p class="muted">Everyone still in stakes on where the price was an hour later.</p>
			</div>
		{/if}
	</div>

	{#if hand}
		<ul class="facts">
			{#each facts as f (f.label)}
				<li class={{ flag: f.flag }}>
					<span class="fl">{f.label}</span>
					<span class="fv num">{f.value}</span>
					{#if f.note}<span class="fn">{f.note}</span>{/if}
				</li>
			{/each}
		</ul>
		{#if wallet}<p class="wallet">{wallet}</p>{/if}
	{/if}
</section>

<style>
	.card {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto auto;
		gap: 0.4rem;
		padding: 0.6rem 0.8rem 0.55rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: flex-end;
		gap: 1rem;
		min-width: 0;
	}
	.hl {
		min-width: 0;
	}
	.kicker,
	.label,
	.fl {
		display: block;
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: #f0b44c;
		white-space: nowrap;
	}
	h2 {
		margin: 0.1rem 0 0;
		font-family: var(--display);
		font-size: 1.55rem;
		font-weight: 900;
		line-height: 1.1;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.since {
		text-align: right;
		flex: none;
	}
	.since .label {
		color: var(--text-3);
	}
	.sv {
		font-family: var(--display);
		font-size: 1.5rem;
		font-weight: 900;
	}
	.plot {
		position: relative;
		min-height: 0;
		height: 100%;
	}
	.empty {
		height: 100%;
		display: grid;
		place-content: center;
		text-align: center;
		gap: 0.2rem;
		font-size: 1.05rem;
	}
	.empty p {
		margin: 0;
	}
	.facts {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(5, minmax(0, 1fr));
		gap: 0.4rem;
	}
	.facts li {
		display: grid;
		gap: 0.05rem;
		padding: 0.35rem 0.55rem;
		border-radius: 8px;
		background: color-mix(in srgb, var(--text) 4%, transparent);
		border-left: 3px solid color-mix(in srgb, var(--text) 18%, transparent);
		min-width: 0;
	}
	.facts li.flag {
		border-left-color: var(--warn);
	}
	.fl {
		color: var(--text-3);
		font-size: 0.6rem;
	}
	.fv {
		font-size: 1.08rem;
		font-weight: 850;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.fn {
		font-size: 0.7rem;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.flag .fn {
		color: var(--warn);
	}
	.wallet {
		margin: 0;
		font-size: 0.74rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	@container lc (max-width: 760px) {
		/* In the phone's single column nothing gives the chart a height: give it one. */
		.card {
			grid-template-rows: auto auto auto auto;
		}
		.plot {
			height: 16rem;
		}
		header {
			flex-wrap: wrap;
		}
		h2 {
			font-size: 1.1rem;
			white-space: normal;
		}
		.kicker {
			white-space: normal;
		}
		.sv {
			font-size: 1.15rem;
		}
		.facts {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		.facts li:last-child {
			grid-column: 1 / -1;
		}
	}
</style>
