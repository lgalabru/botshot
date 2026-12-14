<script lang="ts">
	// Paper Trail, live. One layout for the spectator, the broadcast, a seat and the organizer:
	// the round, the clock, the insiders and the line across the top; the room (the readers'
	// pooled map) on the left; the six tokens in the middle, which the reveal and the finish take
	// over in turn; the tape and the top traders on the right; the readers' board along the bottom.
	// A spectator's trading (and an insider's secret) comes first, above the stage; a seat gets
	// its reader's file below it, the organizer the admin panel.
	//
	// The page runs the show clock on between document updates (they come with each tick, or
	// less often when nothing changes), so hold timers, the reveal's flips and the moments move
	// smoothly; everything is still chosen from the show clock, never from what the page saw.
	import { onDestroy, untrack } from 'svelte';
	import { assignSeats } from '../../show/seats.ts';
	import type { LiveProps } from '../types.ts';
	import AdminPanel from './AdminPanel.svelte';
	import Crowd from './Crowd.svelte';
	import Finish from './Finish.svelte';
	import Markets from './Markets.svelte';
	import Moments from './Moments.svelte';
	import Readers from './Readers.svelte';
	import RevealPanel from './RevealPanel.svelte';
	import Room from './Room.svelte';
	import SeatDock from './SeatDock.svelte';
	import Tape from './Tape.svelte';
	import TopBar from './TopBar.svelte';
	import TradePanel from './TradePanel.svelte';
	import {
		bustAt,
		crossedCells,
		endedWith,
		finalResult,
		flippedCount,
		revealedOutcomes,
		roundStartedAt,
		flowSpark,
		OUTCOMES,
		phaseElapsedMs,
		phaseSpanMs,
		pricePoints,
		readAdmin,
		readerCards,
		readMine,
		readPublic,
		readSettings,
		revealLines,
		ribbonAt,
		roomRows,
		roundStartMs,
		roundStrip,
		tapeLines,
		watchedCodes
	} from './view.ts';

	let { match, doc, viewer, act, replay, seatName, rate, broadcast }: LiveProps = $props();

	const pub = $derived(readPublic(doc.public));
	const mine = $derived(readMine(doc.mine));
	const admin = $derived(viewer.tier === 'admin' ? readAdmin(doc.admin) : null);
	const settings = $derived(readSettings(match.settings));
	const phase = $derived(pub.clock.phase);
	const over = $derived(phase === 'over' || match.phase === 'finished');
	const running = $derived(!over && (replay ? rate > 0 : match.phase === 'running'));
	$effect(() => assignSeats(pub.seats.map((s) => s.seat_id)));

	// The show clock, moved on from the document's by the time since it arrived, never past the
	// phase's end.
	let anchorWall = $state(performance.now());
	let wall = $state(performance.now());
	$effect(() => {
		void doc.clock_ms;
		untrack(() => (anchorWall = performance.now()));
	});
	const timer = setInterval(() => (wall = performance.now()), 200);
	onDestroy(() => clearInterval(timer));
	const extra = $derived(running ? Math.max(0, Math.min((wall - anchorWall) * (rate || 1), pub.clock.ends_in_ms ?? 0)) : 0);
	const now = $derived(doc.clock_ms + extra);

	const span = $derived(phaseSpanMs(phase, settings));
	const elapsed = $derived(phaseElapsedMs(pub, settings, doc.clock_ms, now));
	const roundStart = $derived(over ? (roundStartedAt(doc.events, pub.round) ?? 0) : roundStartMs(pub, settings, doc.clock_ms));
	const strip = $derived(roundStrip(pub, span ? elapsed / span : 0));
	const flipped = $derived(flippedCount(over ? 'over' : phase, elapsed, settings.reveal_ms, pub.companies.length));
	const settled = $derived(phase !== 'reveal' || elapsed >= settings.reveal_ms * 0.8);
	const crossed = $derived(crossedCells(doc.events, roundStart));
	const rows = $derived(roomRows(pub, flipped, crossed, phase === 'trading' ? extra : 0, over ? revealedOutcomes(doc.events, pub.round) : null));
	const truths = $derived(rows.map((r) => (r.truth != null ? OUTCOMES.indexOf(r.truth) : r.story ? OUTCOMES.indexOf(r.story.event) : -1)));
	const cards = $derived(readerCards(pub));
	const points = $derived(pricePoints(doc.series));
	const flow = $derived(flowSpark(doc.series));
	const watched = $derived(phase === 'trading' ? watchedCodes(pub) : []);
	const tape = $derived(tapeLines(pub, watched, roundStart, 40));
	const reveal = $derived(pub.reveal && (phase === 'reveal' || phase === 'break') ? pub.reveal : null);
	const lines = $derived(reveal ? revealLines(pub, flipped) : []);
	const ended = $derived(over ? endedWith(doc.events) : null);
	const result = $derived(finalResult(match.module_results));
	const winner = $derived.by(() => {
		const row = result?.rows.find((r) => r.rank === 1);
		if (row) return { name: seatName(row.seat_id), headline: row.headline };
		if (ended?.winner) return { name: seatName(ended.winner), headline: '' };
		return null;
	});
	const bust = $derived(over ? null : bustAt(doc.events, pub, now, points));
	const ribbon = $derived(over || bust ? null : ribbonAt(doc.events, pub, now, { pot_paid: settings.reveal_ms * 0.8 }));

	const spectator = $derived(mine?.kind === 'spectator' ? mine : null);
	const seatMine = $derived(mine?.kind === 'seat' ? mine : null);
	const controls = $derived(!replay && !broadcast && match.phase === 'running');
	let width = $state(1600);
	const compact = $derived(!broadcast && width < 700);
	const mySeat = $derived(viewer.seat_id ? (pub.seats.find((s) => s.seat_id === viewer.seat_id) ?? null) : null);
</script>

<div class={['ptpage', { broadcast }]}>
	{#if spectator && !broadcast}
		<div class="mine">
			<TradePanel me={spectator} {pub} {act} enabled={controls} tapsPer10s={settings.taps_per_10s} {seatName} elapsedMs={now - doc.clock_ms} />
		</div>
	{/if}

	<div class={['frame', { broadcast }]} bind:clientWidth={width}>
		<div class={['pt', { broadcast, over, phone: !!spectator && !broadcast }]}>
			<TopBar {pub} {strip} spanMs={span} {running} {rate} {over} {winner} {compact} />

			<div class="body">
				<div class="room">
					<Room {rows} {pub} {phase} {compact} title={reveal && flipped < pub.companies.length ? 'The room · revealing' : over ? 'The room · final round' : 'The room'} />
				</div>
				<div class="center">
					{#if over}
						<Finish {pub} {cards} {ended} />
					{:else if reveal}
						<RevealPanel {lines} {reveal} {phase} {flipped} />
					{:else}
						<Markets {pub} {points} since={roundStart} {over} />
					{/if}
				</div>
				<aside class="rail">
					<Tape lines={tape} {watched} {over} />
					<Crowd crowd={pub.crowd} {flow} myName={spectator?.name ?? null} />
				</aside>
				<div class="readers">
					<Readers {cards} {pub} {phase} {truths} {settled} mySeatId={viewer.seat_id} layout={compact ? 'list' : 'row'} />
				</div>
			</div>

			<Moments {ribbon} {bust} winner={!!ended} celebrate={!replay || rate > 0} />
		</div>
	</div>

	{#if !broadcast && (seatMine || admin)}
		<div class="dock">
			{#if seatMine}
				<section class="card"><SeatDock mine={seatMine} seat={mySeat} {pub} deadlineMs={settings.deadline_ms} /></section>
			{/if}
			{#if admin}
				<section class="card"><AdminPanel {admin} {pub} {act} enabled={controls} {seatName} {now} /></section>
			{/if}
		</div>
	{/if}
</div>

<style>
	.ptpage {
		--pt-ink: #8f7cff;
		--pt-red: #ff4d4f;
		--pt-amber: #ffb02e;
		--pt-heat: #ff7a3d;
		--pt-cold: #171c28;
		display: flex;
		flex-direction: column;
		gap: 1rem;
		width: 100%;
		min-width: 0;
	}
	.ptpage.broadcast {
		height: 100%;
		min-height: 0;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		grid-template-rows: minmax(0, 1fr);
	}
	.frame {
		container: pt / inline-size;
	}
	.frame.broadcast {
		height: 100%;
		min-height: 0;
		display: grid;
	}
	.pt {
		position: relative;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.6rem;
		padding: 0.7rem;
		height: 880px;
		border-radius: var(--radius);
		background:
			radial-gradient(45% 55% at 18% 45%, color-mix(in srgb, var(--pt-heat) 7%, transparent), transparent 70%),
			radial-gradient(50% 50% at 100% 0%, color-mix(in srgb, var(--pt-ink) 9%, transparent), transparent 70%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.pt.broadcast {
		height: 100%;
		border: none;
		border-radius: 0;
		padding: 0.6rem 0.9rem 0.7rem;
	}
	.pt.over {
		background:
			radial-gradient(50% 50% at 50% 30%, color-mix(in srgb, var(--gold) 8%, transparent), transparent 70%),
			var(--stage-bg);
	}
	.body {
		display: grid;
		grid-template-columns: minmax(0, 40rem) minmax(0, 1fr) minmax(0, 22rem);
		grid-template-rows: minmax(0, 1fr) 13.2rem;
		grid-template-areas:
			'room center rail'
			'readers readers rail';
		gap: 0.6rem;
		min-height: 0;
	}
	.room {
		grid-area: room;
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.center {
		grid-area: center;
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.rail {
		grid-area: rail;
		display: grid;
		grid-template-rows: minmax(0, 1fr) auto;
		gap: 0.6rem;
		min-height: 0;
		min-width: 0;
	}
	.readers {
		grid-area: readers;
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.pt :global(.bust) {
		--bust-left: 62%;
	}
	.dock {
		display: grid;
		gap: 1rem;
		container: ptdock / inline-size;
	}
	.dock > .card {
		margin-top: 0;
	}
	/* A laptop: the room narrows, the rail too. */
	@container pt (max-width: 1450px) {
		.pt:not(.broadcast) .body {
			grid-template-columns: minmax(0, 34rem) minmax(0, 1fr) minmax(0, 19rem);
		}
	}
	/* The site page tops out near 1220 px, so anything short of the broadcast stage lands here:
	   the rail goes under, the readers wrap. */
	@container pt (max-width: 1300px) {
		.pt:not(.broadcast) {
			height: auto;
		}
		.pt:not(.broadcast) .body {
			grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
			grid-template-rows: 30rem auto 24rem;
			grid-template-areas:
				'room center'
				'readers readers'
				'rail rail';
		}
		.pt:not(.broadcast) .rail {
			grid-template-columns: minmax(0, 1.4fr) minmax(0, 1fr);
			grid-template-rows: minmax(0, 1fr);
		}
		/* Two even rows: eight readers as four and four, not six and two. */
		.pt:not(.broadcast) .readers :global(ol) {
			grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
		}
	}
	/* A phone: one column, every panel at its own height; a spectator's own cards already show
	   the prices, so the market cards go. */
	@container pt (max-width: 700px) {
		.pt:not(.broadcast) {
			padding: 0.45rem;
			gap: 0.45rem;
		}
		.pt:not(.broadcast) .body {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: none;
			grid-auto-rows: auto;
			grid-template-areas: 'room' 'center' 'readers' 'rail';
		}
		.pt:not(.broadcast) .room {
			height: 24rem;
		}
		.pt.phone:not(.broadcast) .center :global(.markets) {
			display: none;
		}
		.pt:not(.broadcast) .center :global(.markets) {
			grid-template-rows: none;
			grid-auto-rows: 7rem;
		}
		.pt:not(.broadcast) .rail {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: 24rem auto;
		}
		.pt:not(.broadcast) .readers :global(ol) {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		.pt:not(.broadcast) :global(.bust) {
			--bust-left: 50%;
		}
		.pt:not(.broadcast) :global(.bust .word) {
			font-size: 2.6rem;
		}
		.pt:not(.broadcast) :global(.ribbon) {
			--ribbon-left: 0.45rem;
			--ribbon-top: 0.45rem;
			--ribbon-width: calc(100% - 0.9rem);
			flex-wrap: wrap;
			gap: 0.2rem 0.6rem;
		}
	}
</style>
