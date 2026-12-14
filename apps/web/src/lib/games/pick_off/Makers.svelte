<script lang="ts">
	// The makers' board, best score first: each maker's quote and width, its inventory against the
	// cap, profit, flow bonus and score, and its state in colour: picked off at the last jump (red,
	// shaken, with what it lost), draining, starving, or the best of the last minute.
	import { onDestroy, untrack } from 'svelte';
	import { flip } from 'svelte/animate';
	import { prefersReducedMotion } from 'svelte/motion';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import TickNumber from '../../show/TickNumber.svelte';
	import { credits, kib, px, signedCredits, STATE_WORD, type MakerRow } from './view.ts';

	let {
		rows,
		seatName,
		mySeatId = null,
		over = false
	}: {
		rows: MakerRow[];
		seatName: (id: string | null) => string;
		mySeatId?: string | null;
		over?: boolean;
	} = $props();

	// Rows change places at most every two seconds: in a close race, or in the warm-up when every
	// score is near zero, the board would otherwise reorder every step and never sit still.
	const HOLD_MS = 2000;
	let order = $state<string[]>([]);
	let movedAt = 0;
	let wake = $state(0);
	let timer: ReturnType<typeof setTimeout> | null = null;
	$effect(() => {
		const ids = rows.map((r) => r.seat.seat_id);
		void wake;
		untrack(() => {
			if (ids.length === order.length && ids.every((id, i) => id === order[i])) return;
			const sameSeats = ids.length === order.length && ids.every((id) => order.includes(id));
			const wait = HOLD_MS - (performance.now() - movedAt);
			if (!sameSeats || over || wait <= 0) {
				order = ids;
				movedAt = performance.now();
			} else if (!timer) {
				timer = setTimeout(() => {
					timer = null;
					wake += 1;
				}, wait);
			}
		});
	});
	onDestroy(() => timer && clearTimeout(timer));
	const shown = $derived.by(() => {
		const byId = new Map(rows.map((r) => [r.seat.seat_id, r]));
		const held = order.map((id) => byId.get(id)).filter((r): r is MakerRow => !!r);
		return held.length === rows.length ? held : rows;
	});
	const dense = $derived(rows.length > 9);
	const size = (r: MakerRow) => (r.seat.model_bytes > 0 ? kib(r.seat.model_bytes) : r.seat.entry.replace(/^House: /, ''));
	const fmt = (n: number) => signedCredits(n);
</script>

<section class={['makers', { dense, over }]} aria-label="The makers, best score first">
	<div class="head">
		<span>#</span>
		<span>Maker</span>
		<span class="r">Quote · width</span>
		<span class="c">Inventory</span>
		<span class="r">Profit</span>
		<span class="r">Bonus</span>
		<span class="r">Score</span>
	</div>
	<ol>
		{#each shown as r, i (r.seat.seat_id)}
			<li class={['row', r.state, { me: r.seat.seat_id === mySeatId, dark: r.seat.dark }]} style:--c={seatColor(r.seat.seat_id)} animate:flip={{ duration: prefersReducedMotion.current ? 0 : 450 }}>
				<!-- The place on the board as shown: while the order is held it may trail the ranking by a moment. -->
				<span class="rank num">{i + 1}</span>
				<span class="who">
					<SeatAvatar seatId={r.seat.seat_id} size={dense ? 24 : 30} out={r.state === 'out'} ring={r.state === 'winner' || r.seat.seat_id === mySeatId} />
					<span class="nm">
						<b title={seatName(r.seat.seat_id)}>{seatName(r.seat.seat_id)}</b>
						<small>
							{#if r.state !== 'steady'}<span class="state">{STATE_WORD[r.state]}</span>{/if}
							{#if r.seat.dark}<span class="state darkw">dark</span>{/if}
							<span class="meta">{size(r)}{#if r.seat.picked_off.loss > 0 && !r.hit} · −{credits(r.seat.picked_off.loss)} at jumps{/if}</span>
						</small>
					</span>
				</span>
				<span class="quote num">
					<span class={['q', 'bid', { missing: !r.seat.bid }]}>{r.seat.full === 'bid' ? 'FULL' : r.seat.bid ? px(r.seat.bid.price) : '—'}</span>
					<span class={['q', 'ask', { missing: !r.seat.ask }]}>{r.seat.full === 'ask' ? 'FULL' : r.seat.ask ? px(r.seat.ask.price) : '—'}</span>
					<small class="sz">{r.seat.bid ? `×${r.seat.bid.size}` : ''}</small>
					<small class="sz">{r.seat.ask ? `×${r.seat.ask.size}` : ''}</small>
					<span class="w">{r.seat.width_ticks != null ? `${r.seat.width_ticks} tick${r.seat.width_ticks === 1 ? '' : 's'} wide` : 'one side only'}</span>
				</span>
				<span class="inv" title="{r.seat.inventory} lots">
					<span class="bar"><i class={r.inv >= 0 ? 'long' : 'short'} style:width="{Math.abs(r.inv) * 50}%"></i></span>
					<span class="n num">{r.seat.inventory > 0 ? '+' : r.seat.inventory < 0 ? '−' : ''}{Math.abs(r.seat.inventory)}</span>
				</span>
				<span class={['money', 'num', r.seat.profit >= 0 ? 'pos' : 'neg']}><TickNumber value={r.seat.profit} format={fmt} /></span>
				<span class="money num bonus">{r.seat.bonus > 0 ? `+${credits(r.seat.bonus)}` : '0.00'}</span>
				<span class="score">
					<b class={['num', r.seat.score >= 0 ? 'pos' : 'neg']}><TickNumber value={r.seat.score} format={fmt} /></b>
					{#if r.delta != null && !over}<small class={['num', r.delta >= 0 ? 'pos' : 'neg']}>{r.delta >= 0 ? '▲' : '▼'} {credits(Math.abs(r.delta))} /min</small>{/if}
				</span>
				{#if r.hit && !over}
					<span class={['hitmark', 'num', { small: !r.hit.big }]} aria-label="Picked off at the jump"><b>−{credits(r.hit.loss)}</b><small>{r.hit.lots} lots picked off</small></span>
				{/if}
			</li>
		{/each}
	</ol>
</section>

<style>
	.makers {
		--cols: 1.5rem minmax(0, 1fr) 7.4rem 5.4rem 5.4rem 4.4rem 6.8rem;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.3rem;
		padding: 0.5rem 0.6rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
		overflow: hidden;
	}
	.head {
		display: grid;
		grid-template-columns: var(--cols);
		gap: 0.6rem;
		padding: 0 0.5rem;
		font-size: 0.66rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-3);
		white-space: nowrap;
	}
	.r {
		text-align: right;
	}
	.c {
		text-align: center;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-auto-rows: minmax(0, 1fr);
		gap: 4px;
		min-height: 0;
		max-height: 100%;
	}
	.row {
		position: relative;
		display: grid;
		grid-template-columns: var(--cols);
		align-items: center;
		gap: 0.6rem;
		padding: 0 0.5rem;
		min-height: 0;
		max-height: 4.2rem;
		border-radius: 6px;
		background: color-mix(in srgb, var(--c) 6%, var(--stage-bg));
		border-left: 4px solid var(--c);
		transition: background 0.4s ease;
	}
	.rank {
		font-size: 1.05rem;
		font-weight: 850;
		color: var(--text-2);
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		min-width: 0;
	}
	.nm {
		display: grid;
		min-width: 0;
		line-height: 1.2;
	}
	.nm b {
		font-size: 1.02rem;
		font-weight: 750;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.nm small {
		display: flex;
		gap: 0.4rem;
		min-width: 0;
		font-size: 0.72rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
	}
	.meta {
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.state {
		font-weight: 900;
		letter-spacing: 0.1em;
		text-transform: uppercase;
	}
	.quote {
		display: grid;
		grid-template-columns: 1fr 1fr;
		column-gap: 0.4rem;
		align-items: baseline;
		font-size: 0.9rem;
		font-weight: 750;
		text-align: right;
		line-height: 1.15;
	}
	.sz {
		font-size: 0.66rem;
		font-weight: 650;
		color: var(--text-3);
	}
	.q.bid {
		color: color-mix(in srgb, var(--up) 75%, var(--text));
	}
	.q.ask {
		color: color-mix(in srgb, var(--down) 75%, var(--text));
	}
	.q.missing {
		color: var(--text-3);
		font-weight: 900;
	}
	.w {
		grid-column: 1 / -1;
		font-size: 0.66rem;
		font-weight: 700;
		color: var(--text-2);
		white-space: nowrap;
	}
	.inv {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 2.4rem;
		align-items: center;
		gap: 0.35rem;
	}
	.bar {
		position: relative;
		height: 8px;
		border-radius: 4px;
		background: color-mix(in srgb, var(--text-3) 18%, transparent);
	}
	.bar::after {
		content: '';
		position: absolute;
		left: 50%;
		top: -2px;
		bottom: -2px;
		border-left: 1px solid var(--text-3);
	}
	.bar i {
		position: absolute;
		top: 0;
		bottom: 0;
		border-radius: 4px;
		transition: width 0.3s ease;
	}
	.bar i.long {
		left: 50%;
		background: var(--up);
	}
	.bar i.short {
		right: 50%;
		background: var(--down);
	}
	.inv .n {
		font-size: 0.82rem;
		font-weight: 700;
		text-align: right;
	}
	.money {
		text-align: right;
		font-size: 0.92rem;
		font-weight: 700;
	}
	.bonus {
		color: var(--gold);
	}
	.score {
		display: grid;
		justify-items: end;
		line-height: 1.15;
	}
	.score b {
		font-size: 1.25rem;
		font-weight: 900;
	}
	.score small {
		font-size: 0.68rem;
		font-weight: 700;
		white-space: nowrap;
	}
	.pos {
		color: var(--up);
	}
	.neg {
		color: var(--down);
	}
	.money.pos,
	.money.neg {
		color: inherit;
	}
	.money.neg {
		color: color-mix(in srgb, var(--down) 80%, var(--text));
	}

	/* States. */
	.best {
		background: color-mix(in srgb, var(--up) 14%, var(--stage-bg));
	}
	.best .state {
		color: var(--up);
	}
	.draining {
		background: color-mix(in srgb, var(--down) 16%, var(--stage-bg));
	}
	.draining .state {
		color: var(--down);
	}
	.starving {
		background: color-mix(in srgb, var(--text-3) 10%, var(--stage-bg));
	}
	.starving .nm b,
	.starving .quote,
	.starving .money {
		opacity: 0.6;
	}
	.starving .state {
		color: var(--text-2);
	}
	.hit {
		background: color-mix(in srgb, var(--down) 30%, var(--stage-bg));
		box-shadow: inset 0 0 0 2px var(--down), 0 0 18px color-mix(in srgb, var(--down) 45%, transparent);
		animation: shake 0.5s cubic-bezier(0.36, 0.07, 0.19, 0.97) 2;
	}
	.hit .state {
		color: #ff9a92;
	}
	/* A stamp over the profit and bonus columns, which the loss has just changed. */
	.hitmark {
		position: absolute;
		right: 7.9rem;
		top: 50%;
		display: grid;
		justify-items: center;
		min-width: 10.4rem;
		padding: 0.15rem 0.5rem;
		border-radius: 5px;
		background: var(--down);
		color: #fff;
		line-height: 1.1;
		transform: translateY(-50%) rotate(-2deg);
		box-shadow: 0 6px 18px rgba(0, 0, 0, 0.45);
		white-space: nowrap;
		pointer-events: none;
	}
	.hitmark b {
		font-family: var(--display);
		font-size: 1.2rem;
		font-weight: 900;
	}
	.hitmark small {
		font-size: 0.66rem;
		font-weight: 750;
	}
	.hitmark.small {
		background: color-mix(in srgb, var(--down) 55%, var(--stage-bg));
		transform: translateY(-50%);
		box-shadow: none;
	}
	.hitmark.small b {
		font-size: 0.95rem;
	}
	.winner {
		background: color-mix(in srgb, var(--gold) 18%, var(--stage-bg));
		border-left-color: var(--gold);
	}
	.winner .state {
		color: var(--gold);
	}
	.out {
		opacity: 0.5;
	}
	.darkw {
		color: var(--warn);
	}
	.me {
		outline: 2px solid color-mix(in srgb, var(--text) 50%, transparent);
	}

	.dense .row {
		gap: 0.5rem;
	}
	.dense .nm b {
		font-size: 0.92rem;
	}
	.dense .nm small {
		font-size: 0.66rem;
	}
	.dense .score b {
		font-size: 1.05rem;
	}
	/* Ten makers or more: one line of quote and no per-minute change, so rows stay apart. */
	.dense .w,
	.dense .sz,
	.dense .score small {
		display: none;
	}
	.dense ol {
		gap: 3px;
	}
	.dense .nm {
		line-height: 1.1;
	}
	.dense .hitmark {
		padding: 0 0.4rem;
		line-height: 1;
	}
	.dense .hitmark small {
		font-size: 0.6rem;
	}
	.dense .rank {
		font-size: 0.9rem;
	}
	.dense .hitmark b {
		font-size: 1rem;
	}
	@keyframes shake {
		10%,
		90% {
			transform: translateX(-1px);
		}
		20%,
		80% {
			transform: translateX(3px);
		}
		30%,
		50%,
		70% {
			transform: translateX(-5px);
		}
		40%,
		60% {
			transform: translateX(5px);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.hit {
			animation: none;
		}
		.row,
		.bar i {
			transition: none;
		}
	}
	/* Narrow: the bonus and the inventory bar give way; a phone keeps name, quote and score. */
	@container po (max-width: 1100px) {
		.makers {
			--cols: 1.4rem minmax(0, 1fr) 7.2rem 3rem 5.2rem 6rem;
		}
		.inv .bar,
		.bonus,
		.head span:nth-child(6) {
			display: none;
		}
		.inv {
			grid-template-columns: 1fr;
		}
		.hitmark {
			right: 7.1rem;
			min-width: 5.2rem;
		}
	}
	/* A phone: name, state and score; the quote is in the book just below. */
	@container po (max-width: 600px) {
		.makers {
			--cols: 1.2rem minmax(0, 1fr) 6.6rem;
			padding: 0.4rem;
		}
		.inv,
		.money,
		.quote,
		.hitmark,
		.head span:nth-child(3),
		.head span:nth-child(4),
		.head span:nth-child(5) {
			display: none;
		}
		.row {
			gap: 0.4rem;
			padding: 0.3rem 0.35rem;
		}
		.score b {
			font-size: 1.05rem;
		}
	}
</style>
