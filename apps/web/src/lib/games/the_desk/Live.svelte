<script lang="ts">
	// The Desk, live. One layout for the spectator, the broadcast, a seat and the organizer: the
	// bracket, the clock and the leader across the top; the worth race under it (standings, the
	// worth chart with the exchange's changes flagged, what is coming); the four desks as columns
	// with the radio beside them; the twelve markets along the bottom. At the bell, the table's
	// result and the bracket. A seat with a desk at this table gets its console in place of the
	// audience view (it can switch back); the organizer gets the admin panel underneath.
	import type { PriceLine } from '../../show/PriceChart.svelte';
	import { assignSeats } from '../../show/seats.ts';
	import type { LiveProps } from '../types.ts';
	import AdminPanel from './AdminPanel.svelte';
	import Console from './Console.svelte';
	import DeskColumn from './DeskColumn.svelte';
	import DeskMoments from './DeskMoments.svelte';
	import Finish from './Finish.svelte';
	import Markets from './Markets.svelte';
	import Race from './Race.svelte';
	import Radio from './Radio.svelte';
	import TopBar from './TopBar.svelte';
	import type { Desk } from './types.ts';
	import {
		agentRows,
		bracket,
		changeMarkers,
		comingRows,
		deskColor,
		deskFlag,
		moveTargets,
		radioRows,
		raceRows,
		readAdmin,
		readMine,
		readPublic,
		readSettings,
		wagesPerMin,
		worthLines
	} from './view.ts';

	let { match, doc, viewer, act, replay, seatName, rate, broadcast }: LiveProps = $props();

	const pub = $derived(readPublic(doc.public));
	const mine = $derived(readMine(doc.mine));
	const admin = $derived(viewer.tier === 'admin' ? readAdmin(doc.admin) : null);
	const settings = $derived(readSettings(match.settings));
	const now = $derived(doc.clock_ms);
	const over = $derived(pub.clock.phase === 'over');
	const running = $derived(match.phase === 'running');
	const ticking = $derived(running && !over);
	$effect(() => assignSeats(match.seats.filter((s) => s.kind !== 'baseline').map((s) => s.id)));

	const start = $derived(settings.start_treasury);
	const setupMs = $derived(settings.setup_s * 1000);
	const tradeMs = $derived((pub.stage.kind === 'final' ? settings.final_s : settings.semi_s) * 1000);
	const letters = $derived(pub.desks.map((d) => d.desk));
	const lineMap = $derived(worthLines(doc.series, letters));
	const lines = $derived.by((): PriceLine[] => {
		const out: PriceLine[] = pub.desks.map((d) => ({ label: `${d.desk} ${d.name}`, color: deskColor(d.desk), points: lineMap.get(d.desk) ?? [] }));
		// A flat line at the starting treasury, so above and below read at a glance.
		const xs = out.flatMap((l) => l.points.map((p) => p[0]));
		const from = Math.min(setupMs, ...xs);
		const to = Math.max(from + 1000, ...xs);
		out.unshift({ label: 'Start', color: 'var(--text-3)', points: [[from, start], [to, start]] });
		return out;
	});
	const markers = $derived(changeMarkers(doc.events));
	const race = $derived(raceRows(pub, lineMap, start));
	const moves = $derived(moveTargets(doc.events));
	const radio = $derived(radioRows(pub.radio, pub.desks));
	const stages = $derived(bracket(match, { stage: doc.stage, pub }));
	const myDesk = $derived(mine?.desk ?? null);
	// The organizer sees every scout's reports beside the public warnings; a seat its own.
	const reports = $derived(admin ? [] : (mine?.scout_reports ?? []));
	const coming = $derived(comingRows(pub.upcoming, reports, now));
	const advance = $derived.by(() => {
		const e = doc.events.findLast((x) => x.kind === 'stage_ended');
		const a = (e?.data as { advance?: unknown } | null)?.advance;
		return Array.isArray(a) ? a.filter((x): x is string => typeof x === 'string') : [];
	});
	const momentCtx = $derived({ stage: doc.stage, desks: pub.desks, seatName, quietUntil: settings.setup_s * 1000 + 15_000 });

	const controls = $derived(!replay && !broadcast && running);
	const consoleFor = $derived(!broadcast && !replay && mine && myDesk && pub.desks.some((d) => d.desk === myDesk) ? mine : null);
	let watching = $state(false);
	const showConsole = $derived(consoleFor != null && !watching && !over);
	const columns = $derived(
		pub.desks.map((d) => {
			const r = agentRows(d, now, moves, over);
			return { d, rows: r.rows, hidden: r.hiddenGone, wages: wagesPerMin(d, settings.tempo), flag: over ? null : deskFlag(d, now) };
		})
	);
</script>

<div class={['frame', { broadcast }]}>
	<div class={['desk', { broadcast, over }]}>
		<TopBar {pub} {stages} {now} {ticking} {rate} {setupMs} {tradeMs} />

		{#if consoleFor}
			<div class="switch">
				<button type="button" class={{ on: !watching }} onclick={() => (watching = false)} disabled={over}>Your console</button>
				<button type="button" class={{ on: watching || over }} onclick={() => (watching = true)}>The broadcast view</button>
			</div>
		{/if}

		{#if showConsole && consoleFor}
			<Console {pub} mine={consoleFor} events={doc.events} series={doc.series} {now} {settings} {act} enabled={controls} />
		{:else if over}
			<Finish {pub} {stages} {lines} {markers} {advance} {start} mySeatId={viewer.seat_id} />
		{:else}
			<Race rows={race} {lines} {markers} {coming} {over} {start} height={broadcast ? 128 : 130} privateNote={reports.length ? 'Scout rows are your desk’s alone.' : null} />
			<div class="floor">
				<div class="desks">
					{#each columns as c (c.d.desk)}
						<DeskColumn desk={c.d} rows={c.rows} hiddenGone={c.hidden} wages={c.wages} flag={c.flag} {start} {over} you={c.d.desk === myDesk} maxAgents={settings.max_agents} />
					{/each}
				</div>
				<Radio rows={radio} />
			</div>
			<Markets markets={pub.markets} upcoming={pub.upcoming} series={doc.series} {now} {over} mine={myDesk as Desk | null} />
		{/if}

		<DeskMoments events={doc.events} lines={lineMap} ctx={momentCtx} />
	</div>
</div>

{#if !broadcast && admin}
	<div class="dock">
		<section class="card">
			<AdminPanel {admin} {pub} events={doc.events} {now} results={match.module_results ?? []} {act} enabled={controls} {seatName} />
		</section>
	</div>
{/if}

<style>
	/* The layout follows the space the page gives the stage, not the window: the same view sits
	   in a narrow page column, a full-width page and the 1600×900 broadcast. */
	.frame {
		container: desk / inline-size;
		--desk-accent: #3fa7d6;
	}
	.frame.broadcast {
		height: 100%;
		min-height: 0;
		display: grid;
	}
	.desk {
		position: relative;
		display: grid;
		grid-template-rows: auto 10.2rem minmax(0, 1fr) 9.6rem;
		gap: 0.5rem;
		padding: 0.55rem;
		height: 880px;
		border-radius: var(--radius);
		background:
			radial-gradient(60% 45% at 50% 0%, color-mix(in srgb, var(--desk-accent) 9%, transparent), transparent 70%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.desk:has(> .switch) {
		grid-template-rows: auto auto 10.2rem minmax(0, 1fr) 9.6rem;
	}
	.desk.over {
		grid-template-rows: auto minmax(0, 1fr);
	}
	.desk.over:has(> .switch) {
		grid-template-rows: auto auto minmax(0, 1fr);
	}
	.desk:has(> :global(.console)) {
		grid-template-rows: auto auto auto;
		height: auto;
	}
	.desk.broadcast {
		height: 100%;
		border: none;
		border-radius: 0;
		padding: 0.5rem 0.75rem 0.6rem;
	}
	.floor {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 18.5rem);
		gap: 0.5rem;
		min-height: 0;
	}
	.desks {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 0.5rem;
		min-height: 0;
		min-width: 0;
	}
	.switch {
		display: flex;
		gap: 0.3rem;
	}
	.switch button {
		border-radius: 999px;
		font-weight: 800;
	}
	.switch .on {
		background: var(--desk-accent);
		border-color: var(--desk-accent);
		color: #0b0e13;
	}
	.dock {
		margin-top: 1rem;
		display: grid;
		gap: 1rem;
	}
	.dock > .card {
		margin-top: 0;
	}
	/* A laptop: the radio folds under the desks; everything at its own height. */
	@container desk (max-width: 1340px) {
		.desk:not(.broadcast) {
			height: auto;
			grid-template-rows: auto auto auto auto;
		}
		.desk:not(.broadcast):has(> .switch) {
			grid-template-rows: auto auto auto auto auto;
		}
		.desk:not(.broadcast) .floor {
			grid-template-columns: minmax(0, 1fr);
		}
		.desk:not(.broadcast) .desks {
			grid-auto-rows: minmax(17rem, auto);
		}
		.desk:not(.broadcast) :global(.radio) {
			max-height: 16rem;
		}
	}
	/* A tablet: two desks a row. */
	@container desk (max-width: 900px) {
		.desk:not(.broadcast) .desks {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		.desk:not(.broadcast) :global(.markets) {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
	/* A phone: one column. */
	@container desk (max-width: 560px) {
		.desk:not(.broadcast) {
			padding: 0.4rem;
		}
		.desk:not(.broadcast) .desks,
		.desk:not(.broadcast) :global(.markets) {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
