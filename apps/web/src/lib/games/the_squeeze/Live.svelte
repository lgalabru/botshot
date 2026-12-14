<script lang="ts">
	// The Squeeze, live. One layout for the spectator, the broadcast, a seat and the organizer: the
	// ring, the cap and the clocks across the top; the shrinking cap as a circle on the left with
	// every seat on the rung it runs; the race with its cut line in the middle over the market and
	// the scores; the crowd's pool and the tape on the right. The cut and the swap take the middle
	// of the screen while they last. Below the stage a spectator gets the betting control, a seat
	// its ladder and Drop now, and the organizer the admin panel.
	import { untrack } from 'svelte';
	import { assignSeats } from '../../show/seats.ts';
	import type { LiveProps } from '../types.ts';
	import AdminPanel from './AdminPanel.svelte';
	import BetPanel from './BetPanel.svelte';
	import Curtain from './Curtain.svelte';
	import Gauge from './Gauge.svelte';
	import MarketChart from './MarketChart.svelte';
	import Pool from './Pool.svelte';
	import Race from './Race.svelte';
	import ScoresChart from './ScoresChart.svelte';
	import SeatDock from './SeatDock.svelte';
	import SqMoments from './SqMoments.svelte';
	import Tape from './Tape.svelte';
	import TopBar from './TopBar.svelte';
	import type { TapeRow } from './types.ts';
	import {
		finalResult,
		gauge,
		lastPayout,
		markPoints,
		marketFlags,
		mergeTape,
		tradePoints,
		poolRows,
		race,
		readAdmin,
		readMine,
		readPublic,
		readSettings,
		ringBands,
		ringClock,
		scoreLines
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

	const clock = $derived(ringClock(pub, settings));
	const rungs = $derived(gauge(pub));
	const board = $derived(race(pub));
	const pool = $derived(poolRows(pub.crowd, pub.seats));
	const payout = $derived(lastPayout(doc.events));
	const marks = $derived(markPoints(doc.series));
	const flags = $derived(marketFlags(doc.events));
	const bands = $derived(ringBands(doc.series, now, !over));
	const lines = $derived(scoreLines(doc.series, pub.seats.map((s) => s.seat_id)));
	const result = $derived(finalResult(match.module_results));
	const dense = $derived(pub.seats.length > 10 && (over || pub.seats.filter((s) => s.zone !== 'out').length > 8));

	// Every rung size seen, by seat and rung, so a drop or a swap can say what it shrank from. The
	// document carries only the rung each seat runs now.
	let known = $state<Record<string, number>>({});
	$effect(() => {
		const seats = pub.seats;
		const events = doc.events;
		untrack(() => remember(seats, events));
	});
	function remember(seats: typeof pub.seats, events: typeof doc.events) {
		const next = { ...known };
		let changed = false;
		for (const s of seats) {
			const k = `${s.seat_id}:${s.rung}`;
			if (s.rung > 0 && s.rung_bytes > 0 && next[k] !== s.rung_bytes) {
				next[k] = s.rung_bytes;
				changed = true;
			}
		}
		for (const e of events) {
			if (e.kind !== 'rung_swapped' && e.kind !== 'dropped') continue;
			const d = (e.data ?? {}) as { seat_id?: string; from_rung?: number | null; to_rung?: number | null; from_bytes?: number; bytes?: number };
			for (const [rung, bytes] of [
				[d.to_rung, d.bytes],
				[d.from_rung, d.from_bytes]
			]) {
				const k = `${d.seat_id}:${rung}`;
				if (d.seat_id && rung && bytes && next[k] !== bytes) {
					next[k] = bytes;
					changed = true;
				}
			}
		}
		if (changed) known = next;
	}
	const bytesOf = (seatId: string, rung: number): number | null => {
		const s = pub.seats.find((x) => x.seat_id === seatId);
		if (s && s.rung === rung && s.rung_bytes > 0) return s.rung_bytes;
		return known[`${seatId}:${rung}`] ?? null;
	};

	// The chart's dots come from the `trades` series, which keeps every trade. A match recorded
	// before that series has only the tape, the last 30: for it the page keeps every trade seen
	// since it opened, and a seek backwards or a new stage starts them again.
	const allTrades = $derived(tradePoints(doc.series));
	let seenTrades = $state<TapeRow[]>([]);
	const trades = $derived(allTrades.length ? allTrades : seenTrades);
	let seenAt = -1;
	let seenStage = -1;
	$effect(() => {
		const t = now;
		const stage = doc.stage;
		const tape = pub.tape;
		untrack(() => {
			const base = stage !== seenStage || t < seenAt ? [] : seenTrades;
			seenStage = stage;
			seenAt = t;
			seenTrades = mergeTape(base, tape);
		});
	});

	const controls = $derived(!replay && !broadcast && match.phase === 'running');
	const me = $derived(viewer.seat_id ? (pub.seats.find((s) => s.seat_id === viewer.seat_id) ?? null) : null);
	const curtain = $derived(pub.clock.phase === 'cut' && pub.last_cut && pub.last_cut.ring === pub.ring ? 'cut' : pub.clock.phase === 'swap' && pub.swap ? 'swap' : null);
</script>

<div class={['frame', { broadcast }]}>
	<div class={['sq', { broadcast, over, dense }]}>
		<TopBar {clock} {ticking} {rate} {over} cap={clock.cap} {result} {seatName} />

		<div class="body">
			<div class="gauge"><Gauge {rungs} {pub} {seatName} {over} mySeatId={viewer.seat_id} /></div>

			<div class="race">
				<Race {board} {pub} {seatName} mySeatId={viewer.seat_id} {dense} {over} />
				{#if curtain}
					<Curtain kind={curtain} {pub} {seatName} {bytesOf} />
				{/if}
			</div>

			<div class="charts">
				<MarketChart points={marks} {flags} {bands} {trades} {now} mark={pub.market.mark} fair={pub.market.fair} {over} />
				<ScoresChart {lines} {bands} {now} line={board.line} {seatName} {over} />
			</div>

			<aside class="rail">
				<Pool crowd={pub.crowd} rows={pool} {clock} {payout} {over} />
				<Tape rows={pub.tape} {seatName} {over} />
			</aside>
		</div>

		<SqMoments events={doc.events} stage={doc.stage} {seatName} {bytesOf} {pub} />
	</div>
</div>

{#if !broadcast && (mine || admin)}
	<div class="dock">
		{#if mine?.kind === 'spectator'}
			<section class="card"><BetPanel me={mine} {pub} {clock} matchId={match.id} {act} enabled={controls} {rate} /></section>
		{:else if mine?.kind === 'seat'}
			<section class="card"><SeatDock {mine} seat={me} {pub} {clock} {settings} matchId={match.id} {act} enabled={controls} {rate} timing={admin?.timing[viewer.seat_id ?? ''] ?? null} /></section>
		{/if}
		{#if admin}
			<section class="card"><AdminPanel {admin} {pub} {settings} {act} enabled={controls} {seatName} {now} /></section>
		{/if}
	</div>
{/if}

<style>
	/* The layout follows the space the page gives the stage, not the window: the same view sits
	   in a narrow page column, a full-width page and the 1600×900 broadcast. */
	.frame {
		container: sq / inline-size;
	}
	.frame.broadcast {
		height: 100%;
		min-height: 0;
		display: grid;
	}
	.sq {
		--safe: #3fcf8e;
		--line: #f2b43c;
		--danger: #ff5a52;
		--out: #6b7280;
		position: relative;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.6rem;
		padding: 0.7rem;
		height: 880px;
		border-radius: var(--radius);
		background:
			radial-gradient(55% 60% at 8% 38%, color-mix(in srgb, #ff5a52 9%, transparent), transparent 70%),
			radial-gradient(50% 50% at 100% 0%, color-mix(in srgb, #7c8cff 7%, transparent), transparent 70%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.sq.broadcast {
		height: 100%;
		border: none;
		border-radius: 0;
		padding: 0.65rem 0.9rem 0.8rem;
	}
	.body {
		display: grid;
		grid-template-columns: minmax(0, 18.5rem) minmax(0, 1fr) minmax(0, 22rem);
		grid-template-rows: minmax(0, 1fr) 15.5rem;
		grid-template-areas:
			'gauge race rail'
			'gauge charts rail';
		gap: 0.6rem;
		min-height: 0;
	}
	.dense .body {
		grid-template-rows: minmax(0, 1fr) 13.5rem;
	}
	.gauge {
		grid-area: gauge;
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.race {
		grid-area: race;
		position: relative;
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.charts {
		grid-area: charts;
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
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
		margin-top: 1rem;
		display: grid;
		gap: 1rem;
		container: sqdock / inline-size;
	}
	/* The grid gap spaces the cards; the site's stacked-card margin would double it. */
	.dock > .card {
		margin-top: 0;
	}
	/* A laptop: the gauge narrows and the rail takes less. */
	@container sq (max-width: 1400px) {
		.sq:not(.broadcast) .body {
			grid-template-columns: minmax(0, 15rem) minmax(0, 1fr) minmax(0, 19rem);
		}
	}
	/* A small laptop or a tablet: the rail and the charts go under the race. */
	@container sq (max-width: 1100px) {
		.sq:not(.broadcast) {
			height: auto;
		}
		.sq:not(.broadcast) .body {
			grid-template-columns: minmax(0, 15rem) minmax(0, 1fr);
			grid-template-rows: minmax(30rem, auto) 15rem auto;
			grid-template-areas:
				'gauge race'
				'charts charts'
				'rail rail';
		}
		.sq:not(.broadcast) .rail {
			grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
			grid-template-rows: 22rem;
		}
	}
	/* A phone: one column, every panel at its own height. */
	@container sq (max-width: 700px) {
		.sq:not(.broadcast) {
			padding: 0.45rem;
		}
		.sq:not(.broadcast) .body {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: auto auto auto auto;
			grid-template-areas: 'race' 'gauge' 'charts' 'rail';
		}
		.sq:not(.broadcast) .charts {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: 13rem 13rem;
		}
		.sq:not(.broadcast) .rail {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: auto 18rem;
		}
	}
</style>
