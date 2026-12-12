<script lang="ts">
	import type { ArenaLive, LeaderRow, Live, LiveEvent, MatchView, SeatId } from '../api/types.ts';
	import Chart, { type ChartSeries } from '../components/Chart.svelte';
	import { clock, pct, position, price, spread, usd } from '../format.ts';
	import EventStream from './EventStream.svelte';
	import {
		assignSlots,
		groupArenas,
		latestDecisions,
		latestFigures,
		promptsFor,
		runDash,
		seatName,
		secondsLeft,
		slotColor,
		turnProgress
	} from './model.ts';
	import { seatColor } from '../show/seats.ts';

	let {
		live,
		events,
		match,
		version,
		epoch,
		mySeatId = null,
		broadcast = false
	}: {
		live: Live;
		events: LiveEvent[];
		match: MatchView;
		version: number;
		epoch: number;
		mySeatId?: SeatId | null;
		/** The 16:9 show layout: the frame around it already carries the standings and the ticker. */
		broadcast?: boolean;
	} = $props();

	const MAX_ON_CHART = 4;
	// On the broadcast the lines take the seat's own colour, the one the standings beside them use.
	const lineColor = (id: SeatId, slot: number) => (broadcast ? seatColor(id) : slotColor(slot));
	const uid = $props.id();

	const seatKind = (id: SeatId) => match.seats.find((s) => s.id === id)?.kind;
	const board = $derived(live.leaderboard);
	const ranked = $derived(board.filter((r) => seatKind(r.seat_id) !== 'baseline'));
	const baselines = $derived(board.filter((r) => seatKind(r.seat_id) === 'baseline'));

	// Seats drawn on the equity chart. Starts as your seat and the leaders; once the viewer picks,
	// their choice stands.
	let picked = $state<SeatId[] | null>(null);
	let slots = $state(new Map<SeatId, number>());
	const chosen = $derived.by(() => {
		if (picked) return picked;
		const ids = ranked.map((r) => r.seat_id);
		const start = mySeatId && ids.includes(mySeatId) ? [mySeatId] : [];
		return [...start, ...ids.filter((id) => id !== mySeatId)].slice(0, 3);
	});
	$effect(() => {
		const next = assignSlots(slots, chosen);
		if ([...next].join() !== [...slots].join()) slots = next;
	});

	function toggle(id: SeatId) {
		const current = [...chosen];
		const i = current.indexOf(id);
		if (i >= 0) current.splice(i, 1);
		else if (current.length < MAX_ON_CHART) current.push(id);
		picked = current;
	}

	let detail = $state<SeatId | null>(null);
	const detailSeat = $derived(detail ?? mySeatId ?? ranked[0]?.seat_id ?? null);

	const arenasBySeat = $derived.by(() => {
		void epoch;
		const map = new Map<SeatId, ArenaLive[]>();
		for (const a of live.arenas) {
			const list = map.get(a.seat_id) ?? [];
			list.push(a);
			map.set(a.seat_id, list.sort((x, y) => x.run - y.run));
		}
		return map;
	});
	const runs = $derived(Math.max(1, ...live.arenas.map((a) => a.run)));
	const groups = $derived.by(() => {
		void epoch;
		return [...groupArenas(live.arenas)];
	});

	const equitySeries = $derived.by((): ChartSeries[] => {
		const out: ChartSeries[] = [];
		for (const id of chosen) {
			const slot = slots.get(id);
			if (slot == null) continue;
			for (const a of arenasBySeat.get(id) ?? []) {
				out.push({ label: `${seatName(match, id)} run ${a.run}`, color: lineColor(id, slot), dash: runDash(a.run), width: 2 });
			}
		}
		for (const row of baselines) {
			out.push({ label: `${seatName(match, row.seat_id)} (mean)`, color: 'var(--reference)', dash: [6, 4], width: 1.5 });
		}
		return out;
	});

	function equityData(): (number | null)[][] {
		const first = live.arenas[0];
		const x = first ? first.series.step : [];
		const out: (number | null)[][] = [x];
		for (const id of chosen) {
			if (slots.get(id) == null) continue;
			for (const a of arenasBySeat.get(id) ?? []) out.push(a.series.equity);
		}
		for (const row of baselines) {
			const mine = arenasBySeat.get(row.seat_id) ?? [];
			out.push(x.map((_, i) => mine.reduce((sum, a) => sum + (a.series.equity[i] ?? 0), 0) / Math.max(1, mine.length)));
		}
		return out;
	}

	// Ticks grow the series arrays in place, so the figures follow the feed's version.
	const figures = $derived.by(() => {
		void version;
		return latestFigures(live.arenas);
	});

	const decisions = $derived(latestDecisions(events));
	const prompts = $derived(promptsFor(match.entries, live.stage));
	const timeLeft = $derived(secondsLeft(live.step, live.steps, live.step_ms));
	const progress = $derived(turnProgress(live.step, live.steps, live.turn, live.turns));
	const dollars = (v: number) => `$${Math.round(v).toLocaleString('en-US')}`;

	function rowLabel(row: LeaderRow): string {
		if (row.rank != null) return String(row.rank);
		return seatKind(row.seat_id) === 'baseline' ? 'ref' : '—';
	}
</script>

<div class={['fp', { broadcast }]}>
	<div class="clock card" aria-label="Turn clock">
		<div class="clock-main">
			<span class="label">{live.segment_label}</span>
			<span class="turn num">Turn {live.turn ?? '—'} <span class="muted">of {live.turns ?? '—'}</span></span>
		</div>
		<div class="turn-bar" role="progressbar" aria-label="Progress through this turn" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(progress * 100)}>
			<div style:width={`${progress * 100}%`}></div>
		</div>
		<div class="clock-side small muted num">
			step {live.step} / {live.steps} · {clock(timeLeft)} left · {(live.step_ms / 1000).toFixed(2)} s per step
		</div>
	</div>

	<div class="grid">
		{#if !broadcast}
		<section class="card board" aria-labelledby="{uid}-lb">
			<h3 id="{uid}-lb">Leaderboard</h3>
			<p class="tiny muted">Mean return across each seat’s runs; spread is best run minus worst. Baselines are for reference and not ranked.</p>
			<div class="table-wrap">
				<table>
					<thead>
						<tr>
							<th class="r">#</th>
							<th>Seat</th>
							<th class="r">Mean</th>
							<th class="r">Spread</th>
							<th><span class="visually-hidden">On chart</span><span aria-hidden="true">Chart</span></th>
						</tr>
					</thead>
					<tbody>
						{#each [...ranked, ...baselines] as row (row.seat_id)}
							{@const slot = slots.get(row.seat_id)}
							{@const isBaseline = seatKind(row.seat_id) === 'baseline'}
							<tr class={{ mine: row.seat_id === mySeatId, baseline: isBaseline, selected: row.seat_id === detailSeat }}>
								<td class="r num">{rowLabel(row)}</td>
								<td>
									<button class="seat-link" type="button" onclick={() => (detail = row.seat_id)} aria-pressed={row.seat_id === detailSeat}>
										{seatName(match, row.seat_id)}
									</button>
									{#if row.seat_id === mySeatId}<span class="tag info">you</span>{/if}
									{#if !row.ranked && !isBaseline}<span class="tag warn" title="Identical to an earlier prompt: earns no points">no points</span>{/if}
								</td>
								<td class="r num">{pct(row.value)}</td>
								<td class="r num muted">{spread(row.spread)}</td>
								<td>
									{#if isBaseline}
										<span class="swatch ref" aria-hidden="true"></span>
									{:else}
										<label class="pick">
											<input
												type="checkbox"
												checked={chosen.includes(row.seat_id)}
												disabled={!chosen.includes(row.seat_id) && chosen.length >= MAX_ON_CHART}
												onchange={() => toggle(row.seat_id)}
												aria-label={`Show ${seatName(match, row.seat_id)} on the equity chart`}
											/>
											{#if slot != null && chosen.includes(row.seat_id)}<span class="swatch" style:background={slotColor(slot)} aria-hidden="true"></span>{/if}
										</label>
									{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			{#if board.length === 0}<p class="muted small">Waiting for the first step.</p>{/if}
		</section>
		{/if}

		<section class="card equity" aria-labelledby="{uid}-eq">
			<div class="spread">
				<h3 id="{uid}-eq">Account value</h3>
				{#if broadcast}
					<span class="small seat-key">
						{#each chosen as id (id)}
							{@const slot = slots.get(id)}
							{#if slot != null}<span class="run-key"><span class="swatch" style:background={lineColor(id, slot)} aria-hidden="true"></span>{seatName(match, id)}</span>{/if}
						{/each}
					</span>
				{:else}
				<span class="tiny muted runs-key">
					{#each Array.from({ length: Math.min(runs, 4) }, (_, i) => i + 1) as r (r)}
						<span class="run-key"><svg width="22" height="6" aria-hidden="true"><line x1="0" y1="3" x2="22" y2="3" stroke="currentColor" stroke-width="2" stroke-dasharray={runDash(r)?.join(' ') ?? ''} /></svg> run {r}</span>
					{/each}
					<span class="run-key"><svg width="22" height="6" aria-hidden="true"><line x1="0" y1="3" x2="22" y2="3" stroke="var(--reference)" stroke-width="1.5" stroke-dasharray="6 4" /></svg> baseline</span>
				</span>
				{/if}
			</div>
			{#if !broadcast}<p class="tiny muted">Pick up to {MAX_ON_CHART} seats in the leaderboard. Colour is the seat; the line style is the run.</p>{/if}
			{#key epoch}
				<Chart label="Account value of the chosen seats, every run, by step" series={equitySeries} getData={equityData} {version} height={broadcast ? 300 : 240} yFormat={dollars} legend={!broadcast} />
			{/key}
		</section>
	</div>

	<section class="card" aria-labelledby="{uid}-px">
		<h3 id="{uid}-px">{broadcast ? 'Price' : 'Price, one chart per run group'}</h3>
		{#if !broadcast}<p class="tiny muted">Every seat’s run {groups.length > 1 ? 'N' : '1'} trades the same market draw, so one price chart serves the whole group.</p>{/if}
		<div class="prices">
			{#each groups as [group, arenas] (group)}
				{@const lead = arenas[0]}
				<figure>
					<figcaption class="small"><strong>{group}</strong> <span class="muted num">mark {price(figures.get(lead.id)?.mark)}</span></figcaption>
					{#key epoch}
						<Chart
							label={`Mark price for ${group}`}
							series={[{ label: 'Mark', color: 'var(--text-2)', width: 1.5 }]}
							getData={() => [lead.series.step, lead.series.mark]}
							{version}
							height={broadcast ? 80 : 130}
							yFormat={(v) => v.toFixed(2)}
							legend={false}
						/>
					{/key}
				</figure>
			{/each}
		</div>
	</section>

	{#if !broadcast}
	<div class="grid">
		<section class="card" aria-labelledby="{uid}-sd">
			{#if detailSeat}
				<h3 id="{uid}-sd">{seatName(match, detailSeat)}{#if detailSeat === mySeatId}{' '}<span class="tag info">you</span>{/if}</h3>
				{#if seatKind(detailSeat) === 'baseline'}
					<p class="muted small">A fixed rule run for reference. It has no prompt and is not ranked.</p>
				{:else if prompts.get(detailSeat)}
					{@const p = prompts.get(detailSeat)!}
					<div class="prompt">
						<div class="tiny muted">Prompt · {p.bytes} bytes{p.carried ? ' · carried over' : ''}</div>
						<pre>{p.text}</pre>
					</div>
				{/if}
				<div class="table-wrap">
					<table>
						<thead><tr><th>Run</th><th>Position</th><th class="r">Account value</th><th>Latest decision</th></tr></thead>
						<tbody>
							{#each arenasBySeat.get(detailSeat) ?? [] as a (a.id)}
								{@const d = decisions.get(a.id)}
								<tr>
									<td class="num">{a.run}{#if a.status !== 'running'}{' '}<span class="tag">{a.status}</span>{/if}</td>
									<td class="num">{position(figures.get(a.id)?.position ?? 0)}</td>
									<td class="r num">{usd(figures.get(a.id)?.equity)}</td>
									<td class="small">
										{#if d}
											<span class={['tag', d.kind === 'decision' ? '' : 'warn']}>{d.kind === 'decision' ? `turn ${d.decision?.turn}` : d.kind}</span>
											{d.text.replace(/^.*?: /, '')}
											{#if d.decision?.say}<div class="say">“{d.decision.say}”</div>{/if}
											{#if d.decision?.memo}<div class="tiny muted">Memo: {d.decision.memo}</div>{/if}
										{:else}
											<span class="muted">none yet</span>
										{/if}
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{:else}
				<p class="muted">Pick a seat in the leaderboard to see its runs.</p>
			{/if}
		</section>

		<section class="card">
			<EventStream {events} {match} />
		</section>
	</div>
	{/if}
</div>

<style>
	.fp {
		display: grid;
		gap: 1rem;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr);
		gap: 1rem;
	}
	.broadcast {
		gap: 0.6rem;
	}
	.broadcast .grid {
		grid-template-columns: minmax(0, 1fr);
	}
	.broadcast .card {
		margin-top: 0;
		padding: 0.6rem 0.9rem;
	}
	.broadcast .prices {
		grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
		gap: 0.6rem;
	}
	.grid > .card + .card {
		margin-top: 0;
	}
	@media (max-width: 900px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.clock {
		display: grid;
		grid-template-columns: auto 1fr auto;
		align-items: center;
		gap: 1rem;
		padding: 0.7rem 1rem;
	}
	@media (max-width: 700px) {
		.clock {
			grid-template-columns: 1fr;
			gap: 0.4rem;
		}
	}
	.clock-main {
		display: flex;
		gap: 0.75rem;
		align-items: baseline;
	}
	.clock .label {
		font-weight: 700;
	}
	.turn {
		font-size: 1.25rem;
		font-weight: 700;
	}
	.turn-bar {
		height: 8px;
		border-radius: 4px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.turn-bar div {
		height: 100%;
		background: var(--accent);
		transition: width 0.2s linear;
	}
	tr.mine td {
		background: var(--info-bg);
	}
	tr.selected td:first-child {
		box-shadow: inset 3px 0 0 var(--accent);
	}
	tr.baseline td {
		color: var(--text-2);
	}
	.seat-link {
		all: unset;
		cursor: pointer;
		font-weight: 600;
		border-radius: 3px;
	}
	.seat-link:hover {
		text-decoration: underline;
	}
	.seat-link:focus-visible {
		outline: 2px solid var(--focus);
	}
	.pick {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		min-height: 1.5rem;
	}
	.swatch.ref {
		background: repeating-linear-gradient(90deg, var(--reference) 0 5px, transparent 5px 8px);
	}
	.runs-key {
		display: flex;
		flex-wrap: wrap;
		gap: 0.7rem;
	}
	.seat-key {
		display: flex;
		flex-wrap: wrap;
		gap: 0.9rem;
		font-weight: 600;
	}
	.run-key {
		display: inline-flex;
		align-items: center;
		gap: 0.25rem;
	}
	.prices {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
		gap: 1rem;
	}
	figure {
		margin: 0;
		min-width: 0;
	}
	figcaption {
		display: flex;
		justify-content: space-between;
		margin-bottom: 0.2rem;
	}
	.prompt {
		background: var(--surface-2);
		border-radius: var(--radius-sm);
		padding: 0.5rem 0.7rem;
		margin-bottom: 0.75rem;
	}
	.prompt pre {
		font-size: 0.85rem;
		margin-top: 0.2rem;
	}
	.say {
		font-style: italic;
		color: var(--text);
	}
</style>
