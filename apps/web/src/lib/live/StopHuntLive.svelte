<script lang="ts">
	import type { ArenaLive, Live, LiveEvent, MatchView, SeatId } from '../api/types.ts';
	import Chart from '../components/Chart.svelte';
	import Icon from '../components/Icon.svelte';
	import { clock, position, price, usd } from '../format.ts';
	import Bracket from '../results/Bracket.svelte';
	import EventStream from './EventStream.svelte';
	import HealthBar from './HealthBar.svelte';
	import { latestFigures, seatName, secondsLeft } from './model.ts';
	import { seatColor } from '../show/seats.ts';

	let {
		live,
		events,
		match,
		version,
		epoch,
		now,
		mySeatId = null,
		broadcast = false
	}: {
		live: Live;
		events: LiveEvent[];
		match: MatchView;
		version: number;
		epoch: number;
		now: number;
		mySeatId?: SeatId | null;
		/** The 1600×900 recording: the frame around it has the clock, the board and the crawl, so
		 *  this draws only the pairings, side by side, each side in its seat's colour. */
		broadcast?: boolean;
	} = $props();

	const uid = $props.id();

	/** Arenas per pairing, ordered as the bracket lists the pairing's seats. */
	const pairings = $derived.by(() => {
		void epoch;
		const round = match.bracket?.rounds.find((r) => r.stage === live.stage);
		const byPairing = new Map<number, ArenaLive[]>();
		for (const a of live.arenas) {
			const key = a.pairing ?? -1;
			byPairing.set(key, [...(byPairing.get(key) ?? []), a]);
		}
		return [...byPairing.entries()]
			.sort(([a], [b]) => a - b)
			.map(([index, arenas]) => {
				const order: (SeatId | null)[] = round?.pairings.find((p) => p.index === index)?.seats ?? [];
				arenas.sort((x, y) => order.indexOf(x.seat_id) - order.indexOf(y.seat_id));
				return { index, arenas };
			});
	});

	// Ticks grow the series arrays in place, so the figures follow the feed's version.
	const figures = $derived.by(() => {
		void version;
		return latestFigures(live.arenas);
	});

	const scores = $derived(new Map(live.leaderboard.map((r) => [r.seat_id, r])));

	/** Knockouts from the last few seconds, shown as a banner nobody can miss. */
	const recentKnockouts = $derived(events.filter((e) => e.kind === 'knockout' && now - Date.parse(e.at) < 8000).slice(-3));

	const isBreak = $derived(live.segment === 'break');
	const breakLeft = $derived(live.resumes_at ? Math.max(0, (Date.parse(live.resumes_at) - now) / 1000) : 0);
	const timeLeft = $derived(secondsLeft(live.step, live.steps, live.step_ms));
	const roundLabel = $derived(match.bracket?.rounds.find((r) => r.stage === live.stage)?.label ?? `${match.stage_label} ${live.stage + 1}`);
</script>

<div class={['sh', { broadcast, many: pairings.length > 2 }]}>
	{#if !broadcast}
	<div class="strip card">
		<div>
			<div class="round">{roundLabel}</div>
			<div class="segment">{live.segment_label}</div>
		</div>
		{#if isBreak}
			<div class="countdown" role="timer" aria-live="off">
				<span class="muted small">Leg 2 starts in</span>
				<span class="big num">{clock(breakLeft)}</span>
				<span class="tiny muted">Seeds swap sides for leg 2.</span>
			</div>
		{:else}
			<div class="countdown">
				<span class="muted small">Step <span class="num">{live.step} / {live.steps}</span></span>
				<span class="big num">{clock(timeLeft)}</span>
				<span class="tiny muted">left in the leg</span>
			</div>
		{/if}
	</div>
	{/if}

	{#if recentKnockouts.length && !broadcast}
		<div class="ko-banner" role="alert">
			{#each recentKnockouts as ko (ko.id)}
				<div><Icon name="bolt" size={20} /> <strong>KNOCKOUT</strong> {ko.text}</div>
			{/each}
		</div>
	{/if}

	{#if broadcast && isBreak}
		<div class="break card">
			<span class="muted">Leg 2 starts in</span>
			<span class="big num">{clock(breakLeft)}</span>
			<span class="muted small">Seeds swap sides for leg 2.</span>
		</div>
	{/if}
	<div class="pairings">
	{#each pairings as pairing (pairing.index)}
		<section class="pairing card" aria-labelledby="{uid}-p{pairing.index}">
			<h3 id="{uid}-p{pairing.index}">Pairing {pairing.index + 1}</h3>
			<div class="split">
				{#each pairing.arenas as arena, side (arena.id)}
					{@const out = arena.status === 'knocked_out'}
					{@const row = scores.get(arena.seat_id)}
					{@const mine = arena.seat_id === mySeatId}
					{@const fig = figures.get(arena.id)}
					<div class={['half', { out, mine }]} style:--seat={seatColor(arena.seat_id)}>
						<div class="who">
							<span class="side tag">{side === 0 ? 'Left' : 'Right'}</span>
							<strong class="name">{seatName(match, arena.seat_id)}</strong>
							{#if mine}<span class="tag info">you</span>{/if}
						</div>
						<HealthBar ratio={fig?.marginRatio ?? null} knockedOut={out} name={seatName(match, arena.seat_id)} />
						<dl class="figures">
							<div><dt>Account value</dt><dd class="num">{usd(fig?.equity)}</dd></div>
							<div><dt>Position</dt><dd class="num">{position(fig?.position ?? 0)}</dd></div>
							<div><dt>Score</dt><dd class="num">{usd(row?.value)}</dd></div>
							<div><dt>Knockouts</dt><dd class="num">{row?.knockouts ?? 0}</dd></div>
						</dl>
						<div class="chart-wrap">
							{#key epoch}
								<Chart
									label={`Mark price in ${seatName(match, arena.seat_id)}’s world`}
									series={[{ label: 'Mark', color: broadcast ? seatColor(arena.seat_id) : side === 0 ? 'var(--series-1)' : 'var(--series-2)', width: 2 }]}
									getData={() => [arena.series.step, arena.series.mark]}
									{version}
									height={broadcast ? (pairings.length > 2 ? 92 : 340) : 150}
									yFormat={(v) => v.toFixed(2)}
									legend={false}
								/>
							{/key}
							<div class="tiny muted num">mark {price(fig?.mark)}</div>
							{#if out}
								<div class="ko-overlay" aria-hidden="true">
									<Icon name="bolt" size={28} />
									<span>KNOCKED OUT</span>
									<span class="tiny">liquidated at step {fig?.step ?? '—'}</span>
								</div>
							{/if}
						</div>
					</div>
				{/each}
			</div>
		</section>
	{/each}
	</div>

	{#if !broadcast}
	<div class="lower">
		{#if match.bracket}
			<section class="card">
				<h3>Bracket</h3>
				<Bracket bracket={match.bracket} {match} current={live.stage} {mySeatId} />
			</section>
		{/if}
		<section class="card">
			<EventStream {events} {match} />
		</section>
	</div>
	{/if}
</div>

<style>
	.sh {
		display: grid;
		gap: 1rem;
	}
	.pairings {
		display: grid;
		gap: 1rem;
	}
	/* Broadcast: pairings side by side, compact, each side edged in its seat's colour. */
	.broadcast {
		gap: 0.6rem;
	}
	.broadcast .pairings {
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 520px), 1fr));
		gap: 0.6rem;
	}
	.broadcast .pairing {
		padding: 0.6rem 0.7rem;
		margin: 0;
	}
	.broadcast .pairing h3 {
		margin: 0 0 0.4rem;
		font-size: 0.72rem;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.broadcast .split {
		gap: 0.6rem;
	}
	.broadcast .half {
		gap: 0.35rem;
		padding: 0.5rem 0.6rem;
		border-left: 4px solid var(--seat);
	}
	.broadcast .half .name {
		color: var(--seat);
	}
	/* The standings beside the pairings carry the score; on a busy round keep only the account value. */
	.broadcast .figures div:nth-child(3),
	.broadcast.many .figures div:nth-child(2),
	.broadcast.many .figures div:nth-child(4) {
		display: none;
	}
	.broadcast .figures {
		display: flex;
		flex-wrap: wrap;
		gap: 0.2rem 1.2rem;
		font-size: 0.85rem;
	}
	.broadcast .figures div {
		display: block;
		min-width: 0;
	}
	.broadcast .figures dt,
	.broadcast .figures dd {
		display: block;
		white-space: nowrap;
	}
	.break {
		display: flex;
		align-items: baseline;
		gap: 1rem;
		justify-content: center;
		margin: 0;
	}
	.sh .card + .card {
		margin-top: 0;
	}
	.strip {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 1rem;
		flex-wrap: wrap;
	}
	.round {
		font-weight: 700;
		font-size: 1.1rem;
	}
	.segment {
		color: var(--text-2);
	}
	.countdown {
		display: grid;
		justify-items: end;
	}
	.big {
		font-size: 1.8rem;
		font-weight: 700;
		line-height: 1.1;
	}
	.ko-banner {
		background: var(--bad);
		color: #fff;
		border-radius: var(--radius);
		padding: 0.8rem 1rem;
		font-size: 1.05rem;
		display: grid;
		gap: 0.3rem;
		animation: flash 0.6s ease-out 2;
	}
	@keyframes flash {
		50% {
			transform: scale(1.015);
			filter: brightness(1.25);
		}
	}
	.split {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 1rem;
	}
	@media (max-width: 760px) {
		.split {
			grid-template-columns: 1fr;
		}
	}
	.half {
		display: grid;
		gap: 0.6rem;
		padding: 0.75rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	.half.mine {
		border-color: var(--info);
	}
	.half.out {
		border-color: var(--bad);
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		flex-wrap: wrap;
	}
	.name {
		font-size: 1.05rem;
	}
	.figures {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 0.5rem;
		margin: 0;
	}
	@media (max-width: 480px) {
		.figures {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
	.figures dt {
		font-size: 0.72rem;
		color: var(--text-2);
		text-transform: uppercase;
		letter-spacing: 0.03em;
	}
	.figures dd {
		margin: 0;
		font-weight: 650;
	}
	.chart-wrap {
		position: relative;
	}
	.ko-overlay {
		position: absolute;
		inset: 0 0 1.2rem;
		display: grid;
		place-content: center;
		justify-items: center;
		gap: 0.2rem;
		background: color-mix(in srgb, var(--surface-2) 70%, transparent);
		color: var(--bad);
		font-weight: 800;
		font-size: 1.3rem;
		letter-spacing: 0.05em;
		border: 2px solid var(--bad);
		border-radius: var(--radius-sm);
	}
	.lower {
		display: grid;
		grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr);
		gap: 1rem;
	}
	@media (max-width: 900px) {
		.lower {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
