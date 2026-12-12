<script lang="ts">
	// Burn Rate, live. One layout for the spectator, the broadcast, a seat and the organizer:
	// the price of thinking across the top, every wallet as a draining gauge on the left, the
	// market and the calls in the middle, the news wire and what just happened on the right.
	// Below the stage, a seat sees its own agent and the organizer gets the admin panel.
	import { seatColor } from '../../show/seats.ts';
	import Ticker from '../../show/Ticker.svelte';
	import Moments from '../generic/Moments.svelte';
	import type { LiveProps } from '../types.ts';
	import AdminPanel from './AdminPanel.svelte';
	import BigThink from './BigThink.svelte';
	import CallStrip from './CallStrip.svelte';
	import Finish from './Finish.svelte';
	import LevelBar from './LevelBar.svelte';
	import Market from './Market.svelte';
	import NewsWire from './NewsWire.svelte';
	import SeatPanel from './SeatPanel.svelte';
	import {
		bigThinkState,
		burnMoments,
		callDots,
		finalRows,
		levelClock,
		levelMarks,
		markLines,
		newsMarkers,
		railEvents,
		readAdmin,
		readMine,
		readPublic,
		readSettings,
		seatRows,
		seatSeries
	} from './view.ts';
	import Wallets from './Wallets.svelte';

	let { match, doc, viewer, act, replay, seatName, rate, broadcast }: LiveProps = $props();

	const pub = $derived(readPublic(doc.public));
	const mine = $derived(readMine(doc.mine));
	const admin = $derived(viewer.tier === 'admin' ? readAdmin(doc.admin) : null);
	const settings = $derived(readSettings(match.settings));
	const now = $derived(doc.clock_ms);
	const over = $derived(pub.clock.phase === 'over');
	const level = $derived(levelClock(pub, settings));
	const rows = $derived(seatRows(pub, settings, now, doc.events));
	const running = $derived(pub.agents.filter((a) => a.status !== 'out').length);
	const lines = $derived(markLines(doc.series));
	const markers = $derived(newsMarkers(doc.events));
	const dots = $derived(callDots(doc.series));
	const levels = $derived(levelMarks(doc.series));
	const big = $derived(bigThinkState(pub.big_think, doc.events, now, settings));
	const rail = $derived(railEvents(doc.events).slice(-12));
	const ended = $derived.by(() => {
		const e = doc.events.findLast((x) => x.kind === 'stage_ended');
		const d = e?.data as { end?: string } | null | undefined;
		return d?.end ?? null;
	});
	const walletLines = $derived(
		over ? pub.agents.map((a) => ({ label: a.name, points: seatSeries(doc.series, 'wallet', a.seat_id), color: seatColor(a.seat_id) })) : []
	);
	const ticking = $derived(match.phase === 'running' && !over);
	const dense = $derived(pub.agents.length > 8);

	const controls = $derived(!replay && !broadcast && match.phase === 'running');
	const me = $derived(viewer.seat_id ? (pub.agents.find((a) => a.seat_id === viewer.seat_id) ?? null) : null);

	const pick = (events: typeof doc.events, afterId: number) => burnMoments(events, afterId, seatName, pub.agents.length);

	let stripH = $state(0);

	const KIND: Record<string, string> = {
		stage_started: 'start',
		level_up: 'level',
		news: 'news',
		news_landed: 'landed',
		decision: 'decided',
		call_wasted: 'wasted',
		cannot_afford: 'broke',
		big_think: 'big think',
		big_think_verdict: 'verdict',
		eliminated: 'out',
		stage_ended: 'end',
		ruling: 'ruling'
	};

	async function advance() {
		await act({ type: 'advance_level' });
	}
</script>

<div class={['frame', { broadcast }]}>
<div class={['burn', { broadcast, dense }]}>
	<LevelBar {level} prices={pub.prices} {running} total={pub.agents.length} bellMs={pub.clock.stage_ends_in_ms} {ticking} speed={rate} {over} {broadcast} />

	<div class="grid">
		<Wallets {rows} mySeatId={viewer.seat_id} {dense} {over} />

		{#if over}
			<div class="finish-wrap">
				<Finish rows={finalRows(pub)} end={ended} {seatName} mySeatId={viewer.seat_id} wallets={walletLines} />
			</div>
		{:else}
			<div class="center">
				<Market tokens={pub.tokens} {lines} {markers} fair={admin?.fair ?? null} />
				<div class="lower">
					<div class="strip" bind:clientHeight={stripH}>
						<CallStrip agents={pub.agents} {dots} {levels} {now} duration={settings.duration_ms} height={Math.max(110, stripH - 40)} />
					</div>
					<BigThink state={big} {seatName} share={settings.big_think_share} />
				</div>
			</div>

			<aside class="right">
				<NewsWire news={pub.news} {now} {settings} limit={broadcast ? 5 : 6} />
				<section class="events" aria-label="Just now">
					<h3>Just now</h3>
					<Ticker items={rail} mode="log" limit={12} label="What just happened" kindLabel={(k) => KIND[k] ?? k.replace(/_/g, ' ')} />
				</section>
			</aside>
		{/if}
	</div>

	<Moments events={doc.events} stage={doc.stage} {seatName} {pick} />
</div>
</div>

{#if !broadcast && (mine || admin)}
	<div class="dock">
		{#if mine}
			<section class="card"><SeatPanel {mine} agent={me} /></section>
		{/if}
		{#if admin}
			<section class="card">
				<AdminPanel {admin} agents={pub.agents} {now} canAdvance={controls && !over && level.nextInMs != null} nextMult={level.nextMult} {advance} />
			</section>
		{/if}
	</div>
{/if}

<style>
	/* The layout follows the space the page gives the stage, not the window: the same view sits
	   in a narrow page column, a full-width page and the 1600×900 broadcast. */
	.frame {
		container: burn / inline-size;
	}
	.frame.broadcast {
		height: 100%;
		min-height: 0;
		display: grid;
	}
	.burn {
		position: relative;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.6rem;
		padding: 0.75rem;
		height: 860px;
		border-radius: var(--radius);
		background:
			radial-gradient(60% 50% at 0% 0%, color-mix(in srgb, #ff6a3d 9%, transparent), transparent 70%),
			radial-gradient(70% 60% at 100% 100%, color-mix(in srgb, #7c4dff 6%, transparent), transparent 70%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.broadcast {
		height: 100%;
		border: none;
		border-radius: 0;
		padding: 0.9rem 1.2rem 1rem;
		gap: 0.7rem;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 34rem) minmax(0, 1fr) minmax(0, 22.5rem);
		grid-template-rows: minmax(0, 1fr);
		gap: 0.7rem;
		min-height: 0;
	}
	.dense .grid {
		grid-template-columns: minmax(0, 35rem) minmax(0, 1fr) minmax(0, 21.5rem);
	}
	.center {
		display: grid;
		grid-template-rows: minmax(0, 1fr) 15.5rem;
		gap: 0.7rem;
		min-height: 0;
		min-width: 0;
	}
	.dense .center {
		grid-template-rows: minmax(0, 1fr) 17.5rem;
	}
	.lower {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 13rem;
		gap: 0.7rem;
		min-height: 0;
	}
	.strip {
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.finish-wrap {
		grid-column: 2 / span 2;
		display: grid;
		min-height: 0;
	}
	.right {
		display: grid;
		grid-template-rows: minmax(0, 1fr) 15.5rem;
		gap: 0.7rem;
		min-height: 0;
		min-width: 0;
	}
	.dense .right {
		grid-template-rows: minmax(0, 1fr) 17.5rem;
	}
	.events {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		grid-template-rows: auto minmax(0, 1fr);
		min-height: 0;
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-radius: var(--radius);
		padding: 0.5rem 0.55rem;
		overflow: hidden;
	}
	.events h3 {
		margin: 0 0 0.4rem;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.events :global(.entry) {
		font-size: 0.78rem;
		padding: 0.22rem 0.45rem;
	}
	.dock {
		margin-top: 1rem;
		display: grid;
		gap: 1rem;
	}
	/* A laptop: the right column folds under the middle one. */
	@container burn (max-width: 1500px) {
		.burn:not(.broadcast) {
			height: auto;
		}
		.burn:not(.broadcast) .grid {
			grid-template-columns: minmax(0, 33rem) minmax(0, 1fr);
			grid-template-rows: auto;
		}
		.burn:not(.broadcast) .center {
			grid-template-rows: 26rem 15.5rem;
		}
		.burn:not(.broadcast) .right {
			grid-column: 1 / -1;
			grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
			grid-template-rows: 18rem;
		}
		.burn:not(.broadcast) .finish-wrap {
			grid-column: 2;
		}
	}
	/* A phone: one column, every panel at its own height. */
	@container burn (max-width: 760px) {
		.burn:not(.broadcast) {
			padding: 0.5rem;
		}
		.burn:not(.broadcast) .grid {
			grid-template-columns: minmax(0, 1fr);
		}
		.burn:not(.broadcast) .center {
			grid-template-rows: 22rem auto;
		}
		.burn:not(.broadcast) .lower {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: 14rem auto;
		}
		.burn:not(.broadcast) .right {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: auto 16rem;
		}
		.burn:not(.broadcast) .finish-wrap {
			grid-column: 1;
		}
	}
</style>
