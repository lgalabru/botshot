<script lang="ts">
	// Earnings Call, live. One layout for the spectator, the broadcast, a seat and the organizer:
	// the call and the price across the top; the podium down the left with the question, the
	// answer and who has heard it; the price chart and the auction in the middle with the
	// transcript under them; the seats and the crowd down the right. Between calls and at the end
	// the standings take the stage. Below it a spectator gets the trading and bidding controls, a
	// seat its own view of the call, and the organizer the admin panel.
	import { onDestroy } from 'svelte';
	import { prefersReducedMotion } from 'svelte/motion';
	import { seatColor } from '../../show/seats.ts';
	import Moments from '../generic/Moments.svelte';
	import type { LiveProps } from '../types.ts';
	import AdminPanel from './AdminPanel.svelte';
	import Auction from './Auction.svelte';
	import Chart from './Chart.svelte';
	import CrowdBox from './CrowdBox.svelte';
	import CrowdPanel from './CrowdPanel.svelte';
	import Podium from './Podium.svelte';
	import SeatDock from './SeatDock.svelte';
	import Seats from './Seats.svelte';
	import Standings from './Standings.svelte';
	import TopBar from './TopBar.svelte';
	import Transcript from './Transcript.svelte';
	import {
		answerMarkers,
		askerTrades,
		bestWorst,
		boardBefore,
		change,
		ecMoments,
		embargoBands,
		embargoView,
		lastBeforeReveal,
		pct,
		podium,
		positionsBefore,
		crowdBefore,
		price,
		priceLine,
		reactsFrom,
		readAdmin,
		readMine,
		readPublic,
		readSettings,
		referenceLevels,
		revealView,
		seatRows,
		settleRows,
		slotRows,
		stageEnded,
		standings,
		toneColor,
		transcript
	} from './view.ts';

	let { match, doc, viewer, act, replay, seatName, rate, broadcast }: LiveProps = $props();

	const pub = $derived(readPublic(doc.public));
	const mine = $derived(readMine(doc.mine));
	const admin = $derived(viewer.tier === 'admin' ? readAdmin(doc.admin) : null);
	const settings = $derived(readSettings(match.settings));
	const ended = $derived(stageEnded(doc.events));
	const finished = $derived(ended && pub.call.no >= pub.call.of);
	const ticking = $derived(match.phase === 'running' && !ended && rate > 0);

	// Show time runs on between documents, so countdowns and spoken words move smoothly; it never
	// runs more than a second and a half past the last document.
	let anchor = $state({ clock: 0, at: 0 });
	let wall = $state(0);
	$effect(() => {
		const at = performance.now();
		anchor = { clock: doc.clock_ms, at };
		wall = at;
	});
	const timer = setInterval(() => (wall = performance.now()), 200);
	onDestroy(() => clearInterval(timer));
	const now = $derived(ticking ? Math.max(doc.clock_ms, anchor.clock + Math.min(1500, Math.max(0, wall - anchor.at) * rate)) : doc.clock_ms);
	const since = $derived(now - doc.clock_ms);

	const line = $derived(priceLine(doc.series));
	const seatIds = $derived(pub.seats.map((s) => s.seat_id));
	const reveal = $derived(revealView(pub, doc.events, now, prefersReducedMotion.current));
	const lastPrice = $derived(lastBeforeReveal(line, reveal.truthAt, pub.market.last ?? pub.market.mid));
	const startOf = $derived.by(() => {
		const m = new Map(pub.board.map((r) => [r.seat_id, r.value - r.delta]));
		return (id: string) => m.get(id) ?? settings.start_bankroll;
	});
	// While the truth card turns, the board stays where it stood before the reveal.
	const board = $derived(reveal.holding && reveal.truthAt != null ? boardBefore(pub.board, doc.series, reveal.truthAt, startOf) : pub.board);
	const truthShown = $derived(pub.truth != null && !reveal.holding);
	const truthV = $derived(truthShown && pub.truth ? pub.truth.v : (admin?.v ?? null));
	const reacts = $derived(reactsFrom(match.entries.map((e) => ({ seat_id: e.seat_id, summary: 'summary' in e ? (e.summary ?? '') : '' }))));
	// At the reveal the game turns positions into cash; show what each seat held into it.
	const held = $derived(reveal.truthAt != null ? positionsBefore(doc.series, seatIds, reveal.truthAt) : null);
	const rows = $derived(
		seatRows({ pub, now, events: doc.events, seatName, reacts, agentDeadlineMs: settings.agent_deadline_ms, board, truthV, positions: held, mark: reveal.truthAt != null ? lastPrice : pub.market.mid })
	);
	const stage = $derived(podium(pub, now));
	const latest = $derived(pub.answers.at(-1) ?? null);
	const embargo = $derived(stage.mode === 'answer' ? embargoView(stage.answer, now, seatIds, line) : null);
	const settle = $derived(pub.truth && held ? settleRows(held, lastPrice, pub.truth.v) : []);
	const bw = $derived(reveal.holding ? { best: null, worst: null } : bestWorst(pub.board));

	const markers = $derived(answerMarkers(pub.answers, seatColor, latest?.no ?? null));
	const bands = $derived(embargoBands(pub.answers, now, seatColor));
	const dots = $derived.by(() => {
		const out = askerTrades(doc.series, pub.answers, line, seatColor, seatName);
		// At the reveal, the true value as a dot where trading stopped: the gap the price jumps.
		if (truthShown && pub.truth && line.length) out.push({ x: line[line.length - 1][0], y: pub.truth.v, color: toneColor(pub.truth.tone) });
		return out;
	});
	const levels = $derived(referenceLevels(pub.call.open, pub.truth, truthShown));
	const span = $derived<[number, number]>([settings.briefing_ms, Math.max(settings.briefing_ms + 1000, settings.call_ms - settings.reveal_ms)]);
	const gap = $derived(
		truthShown && pub.truth
			? { from: lastPrice, to: pub.truth.v, color: toneColor(pub.truth.tone), text: `${price(lastPrice)} → ${price(pub.truth.v)} · ${pct(change(lastPrice, pub.truth.v))}` }
			: null
	);
	const shownPrice = $derived(pub.clock.phase === 'reveal' && !truthShown ? lastPrice : pub.market.mid);
	const slots = $derived(slotRows(doc.events));
	const lines = $derived(transcript(pub.answers, line, now, doc.events));
	const leftMs = $derived(pub.clock.ends_in_ms != null ? Math.max(0, pub.clock.ends_in_ms - since) : null);
	const closesMs = $derived(pub.slot ? Math.max(0, pub.slot.closes_in_ms - since) : 0);
	const dense = $derived(rows.length > 8);

	const table = $derived(ended ? standings(match.module_results, doc.stage, pub.board, seatName, settings.start_bankroll, finished) : []);
	const bestQ = $derived.by(() => {
		let best: { no: number; text: string; move: number } | null = null;
		for (const r of lines) if (!best || Math.abs(r.move) > Math.abs(best.move)) best = { no: r.answer.no, text: r.answer.question, move: r.move };
		return best && Math.abs(best.move) > 0 ? best : null;
	});

	const controls = $derived(!replay && !broadcast && match.phase === 'running');
	const winner = $derived(finished ? seatName(pub.board[0]?.seat_id ?? null) || null : null);
	const pick = (events: typeof doc.events, afterId: number) => ecMoments(events, afterId, { seatName, line, answers: pub.answers, winner });
</script>

<div class={['frame', { broadcast }]}>
	<div class={['ec', { broadcast, ended }]}>
		<TopBar {pub} {settings} {ticking} {rate} {ended} {shownPrice} />

		{#if ended}
			<Standings rows={table} {pub} {finished} {lastPrice} bestQuestion={bestQ} mySeatId={viewer.seat_id} start={settings.start_bankroll} />
		{:else}
			<div class={['body', { dense }]}>
				<div class="pod">
					<Podium
						{pub}
						state={stage}
						{embargo}
						{now}
						{seatIds}
						seatName={(id) => seatName(id)}
						turned={reveal.turned}
						holding={reveal.holding}
						{lastPrice}
						{settle}
						best={bw.best}
						worst={bw.worst}
						{leftMs}
						pendingSlot={stage.mode === 'pending' && slots[0] && !pub.answers.some((a) => a.slot === slots[0].slot) ? { no: slots[0].slot, paid: slots[0].amount } : null}
						slotLeftMs={pub.slot ? Math.max(0, pub.slot.closes_in_ms - since) : null}
					/>
				</div>
				<div class="center">
					<Chart points={line} {markers} {bands} {dots} {levels} ticker={pub.call.ticker} {span} {gap} />
					<Auction slot={pub.slot} {closesMs} rows={slots} phase={pub.clock.phase} totalSlots={pub.slot?.of ?? Math.max(1, Math.floor((settings.call_ms - settings.briefing_ms - settings.closing_ms - settings.reveal_ms) / settings.slot_every_ms))} slotMs={settings.slot_every_ms} />
				</div>
				<div class="seatcol">
					<Seats {rows} mySeatId={viewer.seat_id} latestNo={latest?.no ?? null} truthKnown={truthV != null} settled={truthShown} {dense} />
				</div>
				<div class="tcol">
					<Transcript rows={lines} limit={broadcast ? 3 : 12} scroll={!broadcast} />
				</div>
				<div class="ccol">
					<CrowdBox crowd={reveal.truthAt != null ? { ...pub.crowd, position: crowdBefore(doc.series, reveal.truthAt) } : pub.crowd} limit={broadcast ? 4 : 6} myId={viewer.spectator_id} maxNet={Math.max(10, pub.crowd.count * settings.crowd_max_position * 0.5)} />
				</div>
			</div>
		{/if}

		<Moments events={doc.events} stage={doc.stage} {seatName} {pick} />
	</div>
</div>

{#if !broadcast && (mine || admin)}
	<div class="dock">
		{#if mine?.kind === 'spectator'}
			<section class="card"><CrowdPanel me={mine} {pub} {settings} matchId={match.id} {act} enabled={controls} spectatorId={viewer.spectator_id} /></section>
		{:else if mine?.kind === 'seat'}
			<section class="card"><SeatDock {mine} {pub} {now} {settings} {seatName} seatId={viewer.seat_id} /></section>
		{/if}
		{#if admin}
			<section class="card"><AdminPanel {admin} {pub} {act} enabled={controls} {seatName} /></section>
		{/if}
	</div>
{/if}

<style>
	/* The layout follows the space the page gives the stage, not the window: the same view sits
	   in a narrow page column, a full-width page and the 1600×900 broadcast. */
	.frame {
		container: ec / inline-size;
	}
	.frame.broadcast {
		height: 100%;
		min-height: 0;
		display: grid;
	}
	.ec {
		position: relative;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.6rem;
		padding: 0.7rem;
		height: 860px;
		border-radius: var(--radius);
		background:
			radial-gradient(50% 45% at 18% 30%, color-mix(in srgb, var(--accent-game, #c95fb3) 10%, transparent), transparent 70%),
			radial-gradient(60% 50% at 100% 100%, color-mix(in srgb, #3d7bff 6%, transparent), transparent 70%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.ec.broadcast {
		height: 100%;
		border: none;
		border-radius: 0;
		padding: 0.6rem 0.9rem 0.8rem;
	}
	.body {
		display: grid;
		grid-template-columns: minmax(0, 33rem) minmax(0, 1fr) minmax(0, 26rem);
		grid-template-rows: minmax(0, 1fr) 12rem;
		grid-template-areas:
			'pod center seats'
			'pod tr crowd';
		gap: 0.6rem;
		min-height: 0;
	}
	.pod {
		grid-area: pod;
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.center {
		grid-area: center;
		display: grid;
		grid-template-rows: minmax(0, 1fr) auto;
		gap: 0.6rem;
		min-height: 0;
		min-width: 0;
	}
	.seatcol {
		grid-area: seats;
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.tcol {
		grid-area: tr;
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.ccol {
		grid-area: crowd;
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.dock {
		margin-top: 1rem;
		display: grid;
		gap: 1rem;
	}
	.dock > .card {
		margin-top: 0;
	}
	/* A laptop: the podium and the chart side by side, the seats and the rest underneath. */
	@container ec (max-width: 1400px) {
		.ec:not(.broadcast) {
			height: auto;
		}
		.ec:not(.broadcast) .body {
			grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
			grid-template-rows: 36rem auto 16rem;
			grid-template-areas:
				'pod center'
				'seats seats'
				'tr crowd';
		}
		.ec:not(.broadcast) .seatcol {
			height: 30rem;
		}
	}
	/* A phone: one column, every panel at its own height. */
	@container ec (max-width: 760px) {
		.ec:not(.broadcast) {
			padding: 0.45rem;
		}
		.ec:not(.broadcast) .body {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: auto 26rem auto auto auto;
			grid-template-areas: 'pod' 'center' 'seats' 'tr' 'crowd';
		}
		.ec:not(.broadcast) .seatcol {
			height: auto;
		}
		.ec:not(.broadcast) .tcol {
			height: 22rem;
		}
		.ec:not(.broadcast) .ccol {
			height: 14rem;
		}
	}
</style>
