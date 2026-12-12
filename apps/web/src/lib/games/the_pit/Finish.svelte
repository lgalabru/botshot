<script lang="ts">
	// When a round is over: who won it and with what, the board with this round's points beside
	// the match's, and a chart. After the last round it is the match's finish: the winner, the
	// standings, and points round by round. Nothing here moves on its own.
	import type { DocEvent, ModuleStageResult } from '../../api/types.ts';
	import PriceChart, { type PriceLine } from '../../show/PriceChart.svelte';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { PitPublic } from './types.ts';
	import { chips, doneCount, plural, roundLines, roundStory, signed } from './view.ts';

	let {
		pub,
		progress,
		results,
		winnerId,
		events,
		beatMs,
		seatName,
		mySeatId = null
	}: {
		events: DocEvent[];
		beatMs: number;
		pub: PitPublic;
		/** This round's progress lines. */
		progress: PriceLine[];
		results: ModuleStageResult[];
		/** The round's winner, from its `stage_ended` event. */
		winnerId: string | null;
		seatName: (id: string | null) => string;
		mySeatId?: string | null;
	} = $props();

	const final = $derived(pub.round >= pub.rounds);
	const byId = $derived(new Map(pub.seats.map((s) => [s.seat_id, s])));
	const top = $derived(final ? (pub.board[0]?.seat_id ?? null) : winnerId);
	const champ = $derived(top ? byId.get(top) : undefined);
	const maxPts = $derived(Math.max(1, ...pub.board.map((r) => r.value)));
	const done = $derived(doneCount(pub.seats));
	const bluffs = $derived(pub.seats.reduce((a, s) => a + s.stats.bluffs, 0));
	const ids = $derived(pub.seats.map((s) => s.seat_id));
	const story = $derived(roundStory(events, beatMs).slice(-9));
	const pot = $derived(events.findLast((e) => e.kind === 'pot_paid')?.text ?? null);
	const matchLines = $derived.by((): PriceLine[] => {
		const lines = roundLines(results, ids);
		return pub.seats.map((s) => {
			const pts = lines.get(s.seat_id) ?? [[0, 0]];
			const last = pts.at(-1)!;
			const full: [number, number][] = last[0] < pub.round ? [...pts, [pub.round, s.points.match]] : pts;
			return { label: s.name, color: seatColor(s.seat_id), points: full };
		});
	});
</script>

<section class="finish" aria-label={final ? 'The match is over' : `Round ${pub.round} is over`}>
	<div class="left">
		{#if champ}
			<div class="crown" style:--c={seatColor(champ.seat_id)}>
				<SeatAvatar seatId={champ.seat_id} size={76} ring />
				<div class="words">
					<div class="kicker">{final ? `Winner · most points after ${plural(pub.rounds, 'round')}` : `Round ${pub.round} of ${pub.rounds} · winner`}</div>
					<div class="name" title={champ.name}>{champ.name}</div>
					<div class="line">
						{#if final}
							<b class="num">{chips(champ.points.match)}</b> points · {champ.done_beat != null ? `complete in beat ${champ.done_beat} this round` : `${champ.of - champ.filled} short this round`}
						{:else}
							<b class="num">{chips(champ.points.round)}</b> points this round · {champ.done_beat != null ? `complete in beat ${champ.done_beat}` : `${champ.of - champ.filled} short`} · {plural(champ.stats.deals, 'deal')}
						{/if}
					</div>
				</div>
			</div>
		{/if}
		<ol class="board">
			{#each pub.board as r (r.seat_id)}
				{@const s = byId.get(r.seat_id)}
				<li class={{ first: r.rank === 1, me: r.seat_id === mySeatId, out: r.status === 'out' }} style:--c={seatColor(r.seat_id)}>
					<span class="rk num">{r.rank}</span>
					<SeatAvatar seatId={r.seat_id} size={22} out={r.status === 'out'} />
					<span class="nm">{seatName(r.seat_id)}</span>
					<span class="bar"><i style:width="{Math.max(0, (r.value / maxPts) * 100)}%"></i></span>
					<b class="pts num">{chips(r.value)}</b>
					<span class={['dl', 'num', { up: (r.delta ?? 0) > 0 }]}>{signed(r.delta ?? 0)}</span>
					<span class="st">{s?.done_beat != null ? `✓ b${s.done_beat}` : s ? `${s.of - s.filled} short` : ''}</span>
				</li>
			{/each}
		</ol>
		{#if story.length}
			<div class="story">
				<h3>How round {pub.round} went</h3>
				<ul>
					{#each story as l (l.id)}<li class={l.tone} style:--c={seatColor(l.seat)}>{l.text}</li>{/each}
				</ul>
			</div>
		{/if}
	</div>

	<div class="right">
		<h3>{final ? 'Match points after each round' : `Round ${pub.round}: target units held, beat by beat`}</h3>
		<div class="chart">
			<PriceChart lines={final ? matchLines : progress} height={360} label={final ? 'Match points by round' : 'Target units held by beat'} xFormat={(x) => (Number.isInteger(x) ? (final ? `R${x}` : `b${x}`) : '')} yFormat={(v) => chips(v)} />
		</div>
		<dl class="facts">
			<div><dt>Deals</dt><dd class="num">{pub.deals.length}</dd></div>
			<div><dt>Seats complete</dt><dd class="num">{done.done} of {done.of}</dd></div>
			<div><dt>Bluffs caught</dt><dd class="num">{bluffs}</dd></div>
			<div><dt>Dealer's plan</dt><dd class="num">{pub.solution ? plural(pub.solution.length, 'swap') : '—'}</dd></div>
			<div><dt>Crowd posts</dt><dd class="num">{pub.crowd.posts}</dd></div>
			<div class="wide"><dt>The pot</dt><dd class="potline">{pot ?? `${chips(pub.crowd.pot)} chips`}</dd></div>
		</dl>
	</div>
</section>

<style>
	.finish {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.1fr);
		gap: 1.4rem;
		height: 100%;
		min-height: 0;
		padding: 1rem 1.2rem;
		border-radius: var(--radius);
		background: linear-gradient(160deg, color-mix(in srgb, var(--gold) 9%, var(--stage-panel)), var(--stage-panel) 55%);
		border: 1px solid color-mix(in srgb, var(--gold) 40%, var(--stage-line));
		overflow: hidden;
	}
	.left,
	.right {
		display: grid;
		align-content: start;
		gap: 0.9rem;
		min-width: 0;
		min-height: 0;
	}
	.crown {
		display: flex;
		align-items: center;
		gap: 1rem;
		min-width: 0;
	}
	.words {
		min-width: 0;
	}
	.kicker {
		font-size: 0.78rem;
		font-weight: 900;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--gold);
	}
	.name {
		font-family: var(--display);
		font-size: 2.6rem;
		font-weight: 900;
		line-height: 1.05;
		color: color-mix(in srgb, var(--c) 35%, var(--text));
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.line {
		color: var(--text-2);
	}
	.board {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.3rem;
	}
	.board li {
		display: grid;
		grid-template-columns: 1.6rem auto minmax(0, 1fr) minmax(3rem, 7rem) 3.2rem 3rem 4.6rem;
		align-items: center;
		gap: 0.5rem;
		padding: 0.32rem 0.6rem;
		border-radius: 8px;
		background: color-mix(in srgb, var(--surface-2) 70%, transparent);
		border-left: 3px solid var(--c);
		font-size: 0.9rem;
	}
	.board li.first {
		background: color-mix(in srgb, var(--gold) 16%, var(--surface-2));
	}
	.board li.me {
		outline: 1px solid color-mix(in srgb, var(--c) 60%, transparent);
	}
	.board li.out {
		opacity: 0.55;
	}
	.rk {
		font-weight: 800;
		color: var(--text-3);
	}
	.first .rk {
		color: var(--gold);
	}
	.nm {
		font-weight: 800;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.bar {
		height: 7px;
		border-radius: 4px;
		background: var(--stage-line);
		overflow: hidden;
	}
	.bar i {
		display: block;
		height: 100%;
		background: var(--c);
	}
	.pts {
		text-align: right;
		font-size: 1.05rem;
	}
	.dl {
		text-align: right;
		font-size: 0.78rem;
		color: var(--text-3);
	}
	.dl.up {
		color: var(--up);
	}
	.st {
		font-size: 0.74rem;
		color: var(--text-3);
		white-space: nowrap;
		text-align: right;
	}
	h3 {
		margin: 0;
		font-size: 0.74rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.chart {
		min-width: 0;
	}
	.facts {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.7rem 1rem;
		margin: 0;
	}
	dt {
		font-size: 0.62rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-size: 1.25rem;
		font-weight: 850;
	}
	.facts .wide {
		grid-column: 1 / -1;
	}
	.potline {
		font-size: 0.95rem;
		font-weight: 700;
		color: var(--gold);
	}
	.story {
		display: grid;
		gap: 0.4rem;
		min-height: 0;
	}
	.story ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.25rem;
		font-size: 0.84rem;
	}
	.story li {
		padding: 0.2rem 0.55rem;
		border-left: 3px solid var(--c);
		border-radius: 4px;
		background: color-mix(in srgb, var(--surface-2) 60%, transparent);
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.story li.good {
		color: var(--up);
	}
	.story li.bad {
		color: #ff9a9a;
	}
	.story li.gold {
		color: var(--gold);
		border-left-color: var(--gold);
	}
	@container pit (max-width: 1000px) {
		.finish {
			grid-template-columns: minmax(0, 1fr);
			height: auto;
		}
	}
	@container pit (max-width: 560px) {
		.board li {
			grid-template-columns: 1.4rem auto minmax(0, 1fr) 3rem 3rem;
		}
		.board .bar,
		.board .st {
			display: none;
		}
		.name {
			font-size: 1.8rem;
		}
	}
</style>
