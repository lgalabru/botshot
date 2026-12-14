<script lang="ts">
	// The readers' board: one card per reader in rank order with its own map, its top suspicion,
	// its total and its last round, and how many cells it has over the line right now. A reader
	// that sits on the prior is shown as the baseline: it scores exactly zero by design. At a reveal
	// the totals hold until every company has turned over, then move to the new scores.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import TickNumber from '../../show/TickNumber.svelte';
	import MiniMap from './MiniMap.svelte';
	import type { Phase, PtPublic } from './types.ts';
	import { cellName, heldOrder, prob, scoreText, type ReaderCard } from './view.ts';

	let {
		cards,
		pub,
		phase,
		truths,
		settled,
		mySeatId = null,
		layout = 'row'
	}: {
		cards: ReaderCard[];
		pub: PtPublic;
		phase: Phase;
		truths: number[];
		/** True once the reveal has turned every company: the board shows the new totals. */
		settled: boolean;
		mySeatId?: string | null;
		/** 'row' across the bottom of the stage; 'list' down a phone. */
		layout?: 'row' | 'list';
	} = $props();

	const broken = $derived(pub.companies.map((c) => c.story != null));
	const revealing = $derived(phase === 'reveal' && !settled);
	const shownCards = $derived(revealing ? heldOrder(cards) : cards);
	const n = $derived(cards.length);
	const cell = $derived(layout === 'list' ? 8 : n > 6 ? 8 : n > 4 ? 10 : 12);
	const lastRound = $derived(phase === 'reveal' || phase === 'break' || phase === 'over' ? pub.round : pub.round - 1);
	const statusWord: Record<string, string> = { late: 'Late', invalid: 'Invalid', failed: 'Failed', dark: 'Dark: reads the prior', out: 'Out' };
</script>

<section class={['readers', layout]} aria-label="The readers">
	<header>
		<h3>The readers</h3>
		<span class="hint">{phase === 'trading' ? 'scores stay sealed until the reveal' : phase === 'warmup' ? 'reading the warm-up' : 'total after the last reveal'}</span>
	</header>
	<ol style:--n={n} style:--cols={n <= 4 ? n : Math.ceil(n / 2)}>
		{#each shownCards as r (r.seat_id)}
			{@const shown = revealing ? r.before : r.score}
			<li class={{ me: r.seat_id === mySeatId, out: r.out, winner: r.winner, baseline: r.baseline, lead: r.rank === 1 && !r.out && phase !== 'warmup' }}>
				<div class="top">
					<span class="rank num">{r.rank < 99 ? r.rank : '–'}</span>
					<SeatAvatar seatId={r.seat_id} name={r.name} size={18} out={r.out} />
					<span class="name" title={r.name}>{r.name}</span>
				</div>
				<div class="mid">
					<MiniMap heat={r.heat} prior={pub.prior} line={pub.threshold} {truths} {broken} {cell} label="{r.name}'s map" />
					<div class="nums">
						<span class="score num"><TickNumber value={Math.round(shown)} format={scoreText} /></span>
						{#if revealing}
							<span class="delta muted" title="Round {pub.round} scores land when every company has turned over">sealed</span>
						{:else if r.delta != null && lastRound > 0}
							<span class={['delta', 'num', r.delta > 0 ? 'up' : r.delta < 0 ? 'down' : '']}>R{lastRound} {scoreText(r.delta)}</span>
						{:else}
							<span class="delta muted">–</span>
						{/if}
					</div>
				</div>
				<div class="read">
					{#if r.status !== 'ok' && r.status !== 'late'}
						<span class="flag bad">{statusWord[r.status] ?? r.status}</span>
					{:else if r.baseline}
						<span class="flag base" title="Reads the prior and nothing else: it scores exactly 0 by design">Baseline · 0</span>
					{:else if r.top}
						<span class={['what', { hot: r.top.p >= pub.threshold }]}><span class="cell">{cellName(pub, r.top.company, r.top.outcome)}</span> <b class="num">{prob(r.top.p)}</b></span>
					{/if}
				</div>
				<div class="foot num">
					{#if r.falseAlarms != null}<span class={{ wolf: r.falseAlarms > 0 }}>{r.falseAlarms} false alarm{r.falseAlarms === 1 ? '' : 's'}</span>{/if}
					{#if r.bustsJoined != null}<span class={{ clever: r.bustsJoined > 0 }}>{r.bustsJoined} bust{r.bustsJoined === 1 ? '' : 's'} called</span>{/if}
					{#if r.crying > 0 && phase === 'trading'}<span class="wolf">{r.crying} over the line</span>{/if}
					{#if r.faults > 0}<span class="bad">{r.faults} fault{r.faults === 1 ? '' : 's'}</span>{/if}
				</div>
			</li>
		{/each}
	</ol>
</section>

<style>
	.readers {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.45rem;
		padding: 0.6rem 0.7rem 0.7rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.6rem;
	}
	h3 {
		margin: 0;
		font-size: 0.8rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.hint {
		font-size: 0.72rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(var(--n), minmax(0, 1fr));
		gap: 0.45rem;
		min-height: 0;
	}
	.list ol {
		grid-template-columns: minmax(0, 1fr);
	}
	li {
		display: grid;
		grid-template-rows: auto 1fr auto auto;
		gap: 0.3rem;
		padding: 0.4rem 0.45rem 0.45rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		border: 1px solid var(--stage-line);
		min-width: 0;
		max-width: 22rem;
		transition: border-color 0.4s;
	}
	.list li {
		max-width: none;
		grid-template-columns: minmax(0, 1fr) auto;
		grid-template-rows: auto auto auto;
	}
	.list .top {
		grid-column: 1 / -1;
	}
	.list .mid {
		grid-column: 1 / -1;
	}
	li.lead {
		border-color: var(--gold);
		background: linear-gradient(180deg, color-mix(in srgb, var(--gold) 10%, var(--surface-2)), var(--surface-2));
	}
	li.me {
		outline: 2px solid var(--accent);
	}
	li.out {
		opacity: 0.5;
	}
	li.baseline {
		background: repeating-linear-gradient(135deg, var(--surface-2) 0 8px, color-mix(in srgb, var(--surface-3) 60%, var(--surface-2)) 8px 16px);
	}
	.top {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		min-width: 0;
	}
	.rank {
		font-family: var(--display);
		font-size: 1.15rem;
		font-weight: 900;
		color: var(--text-3);
		min-width: 1ch;
	}
	.lead .rank {
		color: var(--gold);
	}
	.name {
		font-weight: 800;
		font-size: 0.9rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.mid {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-width: 0;
	}
	.nums {
		display: grid;
		gap: 0.1rem;
		min-width: 0;
		flex: 1;
		justify-items: end;
	}
	.score {
		font-family: var(--display);
		font-size: 1.2rem;
		white-space: nowrap;
		font-weight: 900;
		line-height: 1;
	}
	.lead .score {
		color: var(--gold);
	}
	.delta {
		font-size: 0.72rem;
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.muted {
		color: var(--text-3);
	}
	.read {
		display: flex;
		align-items: baseline;
		gap: 0.35rem;
		font-size: 0.76rem;
		min-width: 0;
		min-height: 1.1em;
	}
	/* The cell's name gives way before its number does. */
	.what {
		display: flex;
		gap: 0.3em;
		color: var(--text-2);
		white-space: nowrap;
		min-width: 0;
	}
	.what .cell {
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.what.hot {
		color: #ffb4b0;
		font-weight: 800;
	}
	.what b {
		flex: none;
		font-weight: 900;
	}
	.flag {
		padding: 0 0.35rem;
		border-radius: 0.25rem;
		font-size: 0.62rem;
		font-weight: 900;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		white-space: nowrap;
		flex: none;
	}
	.flag.base {
		background: var(--surface-3);
		color: var(--text-2);
	}
	.flag.bad {
		background: var(--bad);
		color: #fff;
	}
	.foot {
		display: flex;
		flex-wrap: wrap;
		gap: 0 0.5rem;
		font-size: 0.68rem;
		color: var(--text-3);
		min-height: 1em;
		overflow: hidden;
		max-height: 2.2em;
	}
	.wolf {
		color: #ff9a94;
		font-weight: 700;
	}
	.clever {
		color: var(--up);
		font-weight: 700;
	}
	.bad {
		color: var(--bad);
	}
	@media (prefers-reduced-motion: reduce) {
		li {
			transition: none;
		}
	}
</style>
