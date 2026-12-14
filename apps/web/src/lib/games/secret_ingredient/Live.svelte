<script lang="ts">
	// Secret Ingredient, live. Two shows in one match, each with its own layout. The reveal fills
	// the screen with the card. Training (the kitchen) puts the validation chart, the signature,
	// on the left with the card under it, and the board and the crowd's pool on the right; at the
	// buzzer the board's rows turn into locked tags. Service (the dining room) puts the market, the
	// profit lines and the feeds on the left and the profit board on the right; at the end the
	// opened ingredient joins it. Below the stage a spectator gets the backing control, a seat its
	// console and the organizer the admin panel.
	import { untrack } from 'svelte';
	import { assignSeats } from '../../show/seats.ts';
	import type { LiveProps } from '../types.ts';
	import AdminPanel from './AdminPanel.svelte';
	import BackPanel from './BackPanel.svelte';
	import CardMini from './CardMini.svelte';
	import Feeds from './Feeds.svelte';
	import MarketChart from './MarketChart.svelte';
	import Opened from './Opened.svelte';
	import Pool from './Pool.svelte';
	import ProfitChart from './ProfitChart.svelte';
	import RevealCard from './RevealCard.svelte';
	import SeatConsole from './SeatConsole.svelte';
	import ServiceBoard from './ServiceBoard.svelte';
	import SiMoments from './SiMoments.svelte';
	import TopBar from './TopBar.svelte';
	import TrainingBoard from './TrainingBoard.svelte';
	import ValChart from './ValChart.svelte';
	import {
		addFeeds,
		finalResult,
		winnerOf,
		poolShown,
		markPoints,
		payoutText,
		pitSpans,
		poolRows,
		positionTrades,
		profitLines,
		readAdmin,
		readMine,
		readPublic,
		readSettings,
		serviceRows,
		siClock,
		stepTime,
		tastingTimes,
		trainingRows,
		TWIST_WORDS,
		uploadMarks,
		usedFeeds,
		valLines,
		type FeedRow,
		type TradeDot
	} from './view.ts';

	let { match, doc, viewer, act, upload, replay, seatName, rate, broadcast }: LiveProps = $props();

	const pub = $derived(readPublic(doc.public));
	const mine = $derived(readMine(doc.mine));
	const admin = $derived(viewer.tier === 'admin' ? readAdmin(doc.admin) : null);
	const settings = $derived(readSettings(match.settings));
	const phase = $derived(pub.clock.phase);
	const over = $derived(phase === 'over');
	const ticking = $derived(match.phase === 'running' && !over);
	const kitchen = $derived(phase === 'training' || phase === 'buzzer');
	$effect(() => assignSeats(pub.seats.map((s) => s.seat_id)));

	// The show clock between updates: training publishes only when something happens, so the
	// "since the last upload" times and the chart's now line count on by themselves.
	let now = $state(0);
	$effect(() => {
		const base = doc.clock_ms;
		const go = ticking && rate > 0;
		const start = performance.now();
		now = base;
		if (!go) return;
		const id = setInterval(() => (now = base + (performance.now() - start) * rate), 500);
		return () => clearInterval(id);
	});

	const clock = $derived(siClock(pub, settings));
	const result = $derived(finalResult(match.module_results));
	const winner = $derived(over ? winnerOf(pub, doc.events, result) : null);
	const dense = $derived(pub.seats.length > 8);
	const seatIds = $derived(pub.seats.map((s) => s.seat_id));
	const me = $derived(viewer.seat_id ? (pub.seats.find((s) => s.seat_id === viewer.seat_id) ?? null) : null);
	const mySeat = $derived(mine?.kind === 'seat' ? mine : null);

	// Training.
	const trows = $derived(trainingRows(pub, doc.series, now, mySeat));
	const vlines = $derived(valLines(doc.series, pub.seats));
	const vmarks = $derived(uploadMarks(doc.events, vlines, doc.series));
	const tastings = $derived(tastingTimes(settings, pub.tasting.of));
	const trainFrom = $derived(settings.reveal_ms);
	const lockDone = $derived(pub.seats.some((s) => s.locked) || doc.events.some((e) => e.kind === 'buzzer'));
	const trainTo = $derived(tastings.at(-1) ?? settings.reveal_ms + settings.training_ms);

	// Service.
	const marks = $derived(markPoints(doc.series));
	const pits = $derived(pitSpans(doc.events));
	const plines = $derived(profitLines(doc.series, seatIds, pits, marks, settings.step_ms));
	const srows = $derived(serviceRows(pub, doc.series));
	const serviceFrom = $derived(marks.length ? marks[0].t - settings.step_ms : doc.clock_ms);
	const serviceTo = $derived(serviceFrom + (pub.market?.steps ?? settings.service_steps) * settings.step_ms);
	const twist = $derived(pub.opened?.twist ? { step: pub.opened.twist.step, words: TWIST_WORDS[pub.opened.twist.kind] } : null);
	const twistAt = $derived(twist ? stepTime(marks, twist.step, settings.step_ms) : null);
	const pool = $derived(poolRows(pub));
	const payout = $derived(over ? payoutText(doc.events) : null);
	const used = $derived(usedFeeds(pub.opened));

	// Seat trades and the feeds' history are not in the document: gathered while the page
	// watches, started over on a seek backwards or a new stage.
	let trades = $state<TradeDot[]>([]);
	let feeds = $state<FeedRow[]>([]);
	let positions: Map<string, number> | null = null;
	let seenStage = -1;
	let seenStep = -1;
	$effect(() => {
		const p = pub;
		const stage = doc.stage;
		untrack(() => {
			const step = p.market?.step ?? -1;
			if (stage !== seenStage || step < seenStep) {
				trades = [];
				feeds = [];
				positions = null;
			}
			seenStage = stage;
			seenStep = step;
			const fresh = positionTrades(positions, p);
			// Thin the older half rather than cut it, so the whole service keeps its dots.
			if (fresh.length) {
				let next = [...trades, ...fresh];
				if (next.length > 4000) next = [...next.slice(0, -1000).filter((_, i) => i % 2 === 0), ...next.slice(-1000)];
				trades = next;
			}
			const next = addFeeds(feeds, p.market);
			if (next !== feeds) feeds = next;
			positions = new Map(p.seats.map((s) => [s.seat_id, s.position]));
		});
	});

	const controls = $derived(!replay && !broadcast && match.phase === 'running');
</script>

<div class={['frame', { broadcast }]}>
	<div class={['si', phase, { broadcast, dense }]}>
		<TopBar {clock} {pub} {ticking} {rate} {winner} pool={poolShown(pub, doc.events)} {seatName} tastingMs={settings.tasting_ms} />

		{#if phase === 'reveal'}
			<RevealCard {pub} {settings} matchId={match.id} {ticking} {rate} links={!broadcast} />
		{:else if kitchen}
			<div class="kitchen">
				<div class="chart">
					<ValChart lines={vlines} marks={vmarks} {tastings} seats={pub.seats} from={trainFrom} to={trainTo} {now} k={pub.tasting.k} nextInMs={pub.tasting.next_in_ms} over={phase !== 'training'} mySeatId={viewer.seat_id} />
				</div>
				<div class="cardmini"><CardMini {pub} {settings} /></div>
				<div class="board"><TrainingBoard rows={trows} {settings} locked={phase === 'buzzer'} {lockDone} mySeatId={viewer.seat_id} {dense} /></div>
				<div class="pool"><Pool {pub} rows={pool} payout={null} max={dense ? 6 : 8} /></div>
			</div>
		{:else}
			<div class={['dining', { ending: over && !!pub.opened }]}>
				<div class="market"><MarketChart points={marks} steps={pub.market?.steps ?? settings.service_steps} {pits} {trades} {twist} mark={pub.market?.mark ?? 100} fair={pub.market?.fair ?? 100} {seatName} {over} /></div>
				<div class="profit"><ProfitChart lines={plines} from={serviceFrom} to={serviceTo} {twistAt} {seatName} mySeatId={viewer.seat_id} /></div>
				<div class="feeds"><Feeds rows={feeds} card={pub.card} now={pub.market?.feeds ?? []} {used} /></div>
				<div class="board"><ServiceBoard rows={srows} stepMs={settings.step_ms} {over} mySeatId={viewer.seat_id} {dense} maxPosition={settings.max_position} /></div>
				<div class="pool">
					{#if over && pub.opened}
						<Opened opened={pub.opened} card={pub.card} {payout} />
					{:else}
						<Pool {pub} rows={pool} payout={null} max={dense ? 5 : 6} />
					{/if}
				</div>
			</div>
		{/if}

		<SiMoments events={doc.events} stage={doc.stage} {seatName} seats={pub.seats} />
	</div>
</div>

{#if !broadcast && (mine || admin)}
	<div class="dock">
		{#if mine?.kind === 'spectator'}
			<section class="card"><BackPanel me={mine} {pub} matchId={match.id} {act} enabled={controls} /></section>
		{:else if mine?.kind === 'seat'}
			<section class="card"><SeatConsole {mine} seat={me} {pub} {settings} matchId={match.id} {act} {upload} enabled={controls} {rate} events={doc.events} /></section>
		{/if}
		{#if admin}
			<section class="card"><AdminPanel {admin} {pub} {settings} {act} {upload} enabled={controls} {seatName} /></section>
		{/if}
	</div>
{/if}

<style>
	/* The layout follows the space the page gives the stage, not the window: the same view sits in
	   a narrow page column, a full-width page and the 1600×900 broadcast. */
	.frame {
		container: si / inline-size;
	}
	.frame.broadcast {
		height: 100%;
		min-height: 0;
		display: grid;
	}
	.si {
		--si-kitchen: #9b7cf0;
		--si-service: #3fc1c9;
		position: relative;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.6rem;
		padding: 0.7rem;
		height: 880px;
		border-radius: var(--radius);
		background:
			radial-gradient(55% 60% at 0% 30%, color-mix(in srgb, var(--tone) 11%, transparent), transparent 70%),
			radial-gradient(50% 50% at 100% 0%, color-mix(in srgb, var(--tone) 6%, transparent), transparent 70%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		overflow: hidden;
		--tone: var(--si-kitchen);
	}
	.si.service,
	.si.over {
		--tone: var(--si-service);
	}
	.si.broadcast {
		height: 100%;
		border: none;
		border-radius: 0;
		padding: 0.65rem 0.9rem 0.8rem;
	}
	.kitchen {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 47rem);
		grid-template-rows: minmax(0, 1fr) auto;
		grid-template-areas:
			'chart board'
			'card pool';
		gap: 0.6rem;
		min-height: 0;
	}
	.dining {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 41rem);
		grid-template-rows: minmax(0, 1.25fr) minmax(0, 1fr) auto;
		grid-template-areas:
			'market board'
			'profit board'
			'feeds pool';
		gap: 0.6rem;
		min-height: 0;
	}
	.kitchen > div,
	.dining > div {
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.chart {
		grid-area: chart;
	}
	.cardmini {
		grid-area: card;
	}
	.board {
		grid-area: board;
	}
	.pool {
		grid-area: pool;
	}
	.market {
		grid-area: market;
	}
	.profit {
		grid-area: profit;
	}
	.feeds {
		grid-area: feeds;
	}
	.dining .feeds {
		height: 8.4rem;
	}
	.dining .pool {
		height: 8.4rem;
	}
	/* The opened ingredient can run a line or two past the pool's height on a narrower stage: the
	   row grows rather than cut off the twist. */
	.dining.ending .feeds,
	.dining.ending .pool {
		height: auto;
		min-height: 8.4rem;
	}
	.kitchen .cardmini,
	.kitchen .pool {
		height: 13.5rem;
	}
	.dense .kitchen .cardmini,
	.dense .kitchen .pool {
		height: 11.5rem;
	}
	.dock {
		margin-top: 1rem;
		display: grid;
		gap: 1rem;
	}
	.dock > .card {
		margin-top: 0;
		min-width: 0;
	}
	/* A laptop: the right column narrows. */
	@container si (max-width: 1400px) {
		.si:not(.broadcast) .kitchen {
			grid-template-columns: minmax(0, 1fr) minmax(0, 40rem);
		}
		.si:not(.broadcast) .dining {
			grid-template-columns: minmax(0, 1fr) minmax(0, 35rem);
		}
	}
	/* A small laptop or a tablet: one column, every panel at its own height. */
	@container si (max-width: 1100px) {
		.si:not(.broadcast) {
			height: auto;
		}
		.si:not(.broadcast) .kitchen {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: 22rem auto auto auto;
			grid-template-areas: 'chart' 'board' 'pool' 'card';
		}
		.si:not(.broadcast) .dining {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: auto 16rem 13rem auto auto;
			grid-template-areas: 'board' 'market' 'profit' 'feeds' 'pool';
		}
		.si:not(.broadcast) .kitchen .cardmini,
		.si:not(.broadcast) .kitchen .pool,
		.si:not(.broadcast) .dining .pool,
		.si:not(.broadcast) .dining .feeds {
			height: auto;
		}
	}
	@container si (max-width: 560px) {
		.si:not(.broadcast) {
			padding: 0.45rem;
		}
		.si:not(.broadcast) .kitchen {
			grid-template-rows: 17rem auto auto auto;
		}
		.si:not(.broadcast) .dining {
			grid-template-rows: auto 13rem 11rem auto auto;
		}
	}
</style>
