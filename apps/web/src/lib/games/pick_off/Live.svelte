<script lang="ts">
	// Pick-Off, live. One layout for the spectator, the broadcast, a maker's seat and the organizer:
	// the clock, PICK's reference, the tip and the flow bonus across the top; the book on the left
	// with every maker resting in it; the makers' board in the middle over the market, flow and
	// scores charts; the crowd and the tape on the right. Moments take the middle as banners. Below
	// the stage a spectator gets the trading phone (above it, on a phone), a seat its model's
	// view and the organizer the admin panel.
	import { untrack } from 'svelte';
	import { assignSeats } from '../../show/seats.ts';
	import type { LiveProps } from '../types.ts';
	import AdminPanel from './AdminPanel.svelte';
	import Book from './Book.svelte';
	import Crowd from './Crowd.svelte';
	import FlowChart from './FlowChart.svelte';
	import Makers from './Makers.svelte';
	import MarketChart from './MarketChart.svelte';
	import PoMoments from './PoMoments.svelte';
	import ScoresChart from './ScoresChart.svelte';
	import SeatDock from './SeatDock.svelte';
	import Tape from './Tape.svelte';
	import TopBar from './TopBar.svelte';
	import TradePanel from './TradePanel.svelte';
	import type { Trade } from './types.ts';
	import {
		bookView,
		bucketFor,
		finalResult,
		flowBars,
		jumpFlags,
		makerRows,
		mergeTape,
		readAdmin,
		readMine,
		readPublic,
		readSettings,
		recentPulls,
		refPoints,
		scoreLines,
		tapeLines,
		tipWindows,
		topView
	} from './view.ts';

	let { match, doc, viewer, act, replay, seatName, rate, broadcast }: LiveProps = $props();

	const pub = $derived(readPublic(doc.public));
	const mine = $derived(readMine(doc.mine));
	const admin = $derived(viewer.tier === 'admin' ? readAdmin(doc.admin) : null);
	const settings = $derived(readSettings(match.settings));
	const now = $derived(doc.clock_ms);
	const over = $derived(pub.clock.phase === 'over');
	const ticking = $derived(match.phase === 'running' && !over);
	$effect(() => assignSeats(pub.seats.map((s) => s.seat_id)));

	const top = $derived(topView(pub, settings));
	const pulls = $derived(recentPulls(doc.events, now));
	const book = $derived(bookView(pub, settings, now, pulls));
	const rows = $derived(makerRows(pub, settings, now));
	const points = $derived(refPoints(doc.series));
	const jumps = $derived(jumpFlags(doc.series));
	const tips = $derived(tipWindows(doc.events, pub.tip, now));
	// A minute of axis (or the whole stage, if shorter) from the start, so early bars stay thin.
	const minSpanMs = $derived(Math.min(60_000, settings.duration_s * 1000));
	const span = $derived(Math.max(minSpanMs, Math.max(now, points.at(-1)?.t ?? 0) - (points[0]?.t ?? 0)));
	const bucketMs = $derived(bucketFor(span, settings.step_ms));
	const lines = $derived(scoreLines(doc.series, pub.seats.map((s) => s.seat_id)));
	const tape = $derived(tapeLines(pub.tape, now, 30));
	const result = $derived(finalResult(match.module_results));
	const bytesOf = (seatId: string) => pub.seats.find((s) => s.seat_id === seatId)?.model_bytes || null;

	// The chart's dots: the document's tape holds only the last 40 fills, so the page keeps every
	// fill it has seen since it opened; a seek backwards or a new stage starts them again.
	let seen = $state<Trade[]>([]);
	let seenAt = -1;
	let seenStage = -1;
	$effect(() => {
		const t = now;
		const stage = doc.stage;
		const fills = pub.tape;
		untrack(() => {
			const base = stage !== seenStage || t < seenAt ? [] : seen;
			seenStage = stage;
			seenAt = t;
			seen = mergeTape(base, fills);
		});
	});
	const bars = $derived(flowBars(doc.series, bucketMs, seen));

	const controls = $derived(!replay && !broadcast && match.phase === 'running');
	const me = $derived(viewer.seat_id ? (pub.seats.find((s) => s.seat_id === viewer.seat_id) ?? null) : null);
	const spectator = $derived(mine?.kind === 'spectator' ? mine : null);
</script>

<div class={['root', { broadcast, phone: !!spectator }]}>
	<div class={['po', { broadcast, over, dense: pub.seats.length > 9 }]}>
		<TopBar {top} {ticking} {rate} {now} {result} {seatName} />

		<div class="body">
			<div class="book"><Book {book} {seatName} {over} /></div>
			<div class="makers"><Makers {rows} {seatName} mySeatId={viewer.seat_id} {over} /></div>
			<div class="charts">
				<MarketChart {points} {jumps} {tips} trades={seen} {now} {over} {minSpanMs} />
				<FlowChart {bars} {bucketMs} {jumps} {tips} net={pub.crowd.net_10s} tipping={!!top.tip} {now} {over} {minSpanMs} />
				<ScoresChart {lines} {jumps} {now} mySeatId={viewer.seat_id} {over} {minSpanMs} />
			</div>
			<aside class="rail">
				<Crowd crowd={pub.crowd} myName={spectator?.name ?? null} {over} />
				<Tape lines={tape} {seatName} {over} />
			</aside>
		</div>

		<PoMoments events={doc.events} stage={doc.stage} {seatName} {bytesOf} />
	</div>

	{#if !broadcast && (mine || admin)}
		<div class="dock">
			{#if spectator}
				<section class="card phonecard"><TradePanel me={spectator} {pub} {settings} matchId={match.id} {act} enabled={controls} {rate} /></section>
			{:else if mine?.kind === 'seat'}
				<section class="card"><SeatDock {mine} seat={me} {settings} timing={admin?.timing[viewer.seat_id ?? ''] ?? null} /></section>
			{/if}
			{#if admin}
				<section class="card"><AdminPanel {admin} {pub} {settings} {act} enabled={controls} {seatName} {now} /></section>
			{/if}
		</div>
	{/if}
</div>

<style>
	/* The layout follows the space the page gives the stage, not the window: the same view sits
	   in a narrow page column, a full-width page and the 1600×900 broadcast. */
	.root {
		--po: #2f9e8f;
		--tip: #f2b43c;
		container: po / inline-size;
		display: grid;
		gap: 1rem;
	}
	.root.broadcast {
		height: 100%;
		min-height: 0;
	}
	.po {
		position: relative;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.6rem;
		padding: 0.7rem;
		height: 880px;
		border-radius: var(--radius);
		background:
			radial-gradient(55% 60% at 0% 40%, color-mix(in srgb, var(--po) 10%, transparent), transparent 70%),
			radial-gradient(50% 50% at 100% 0%, color-mix(in srgb, var(--tip) 6%, transparent), transparent 70%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		overflow: hidden;
		font-variant-numeric: tabular-nums;
	}
	.po.broadcast {
		height: 100%;
		border: none;
		border-radius: 0;
		padding: 0.6rem 0.9rem 0.8rem;
	}
	.body {
		display: grid;
		grid-template-columns: minmax(0, 24.5rem) minmax(0, 1fr) minmax(0, 19.5rem);
		grid-template-rows: minmax(0, 1fr) 15rem;
		grid-template-areas:
			'book makers rail'
			'charts charts rail';
		gap: 0.6rem;
		min-height: 0;
	}
	.dense .body {
		grid-template-rows: minmax(0, 1fr) 13.5rem;
	}
	.book {
		grid-area: book;
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.makers {
		grid-area: makers;
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.charts {
		grid-area: charts;
		display: grid;
		grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr) minmax(0, 1fr);
		gap: 0.6rem;
		min-height: 0;
		min-width: 0;
	}
	.rail {
		grid-area: rail;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.6rem;
		min-height: 0;
		min-width: 0;
	}
	.dock {
		display: grid;
		gap: 1rem;
	}
	/* The grid gap spaces the cards; the site's stacked-card margin would double it. */
	.dock > .card {
		margin-top: 0;
	}
	/* A page column or a laptop: three columns would squeeze the makers board, so the rail goes
	   under the charts. The broadcast keeps its three columns at 1600 wide. */
	@container po (max-width: 1450px) {
		.po:not(.broadcast) {
			height: auto;
		}
		.po:not(.broadcast) .body {
			grid-template-columns: minmax(0, 22rem) minmax(0, 1fr);
			grid-template-rows: minmax(34rem, auto) 15rem 24rem;
			grid-template-areas:
				'book makers'
				'charts charts'
				'rail rail';
		}
		.po:not(.broadcast) .rail {
			grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
			grid-template-rows: minmax(0, 1fr);
		}
	}
	/* A phone: one column, the trading phone first. */
	@container po (max-width: 700px) {
		.root.phone .dock {
			order: -1;
		}
		.phonecard {
			padding: 0;
			border: none;
			background: none;
		}
		.po:not(.broadcast) {
			padding: 0.45rem;
		}
		.po:not(.broadcast) .body {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: auto 30rem auto auto;
			grid-template-areas: 'makers' 'book' 'charts' 'rail';
		}
		.po:not(.broadcast) .charts {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: 12rem 10rem 10rem;
		}
		.po:not(.broadcast) .rail {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: auto 20rem;
		}
	}
</style>
