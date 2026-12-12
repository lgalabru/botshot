<script lang="ts">
	// The price ladder in the middle of the table: bids grow left from the price, asks grow right,
	// each bar split by the seats resting there (forced quotes starred), and the true sum drawn as
	// a fixed gold line through it. A bid above the line or an ask below it is on the wrong side
	// of the truth: whoever rests there loses chips if it fills.
	import { seatColor } from '../../show/seats.ts';
	import type { Ladder } from './view.ts';

	let {
		ladder,
		sum,
		last,
		volume,
		range,
		seatName,
		empty
	}: {
		ladder: Ladder;
		sum: number | null;
		last: number | null;
		volume: number;
		range: [number, number];
		seatName: (id: string | null) => string;
		/** What to say when nothing rests. */
		empty: string;
	} = $props();

	const short = (id: string) => {
		const n = seatName(id);
		return n.length > 14 ? `${n.slice(0, 13)}…` : n;
	};
	const pct = (size: number) => `${Math.max(4, (size / ladder.maxSize) * 100)}%`;
</script>

<section class="ladder" aria-label="Order book against the true sum">
	<header>
		<span class="title">The book</span>
		<span class="meta">last <b class="num">{last ?? '—'}</b></span>
		<span class="meta">traded <b class="num">{volume}</b> lots</span>
		<span class="meta range">prices {range[0]}–{range[1]}</span>
	</header>
	<div class="cols" aria-hidden="true"><span class="cb">who would buy</span><span class="cp">price</span><span class="ca">who would sell</span></div>
	<div class="rows">
		{#if !ladder.rows.length}
			{#if sum != null}<div class="sumline solo"><span class="pill">True sum <b class="num">{sum}</b></span></div>{/if}
			<p class="empty">{empty}</p>
		{/if}
		{#each ladder.rows as r, i (r.price)}
			{#if ladder.sumAt === i && !ladder.sumOnRow}
				<div class="sumline"><span class="pill">True sum <b class="num">{sum}</b></span></div>
			{/if}
			<div class={['row', { wrong: r.wrong, onsum: ladder.sumOnRow && ladder.sumAt === i }]}>
				<div class="who left">
					{#each r.bids.slice(0, 1) as b (b.seat_id)}
						<span class="nm" style:color={seatColor(b.seat_id)}>{short(b.seat_id)}</span><span class="sz num" style:color={seatColor(b.seat_id)}>{b.size}{b.forced ? '★' : ''}</span>
					{/each}
					{#if r.bids.length > 1}<span class="more">+{r.bids.length - 1} more</span>{/if}
				</div>
				<div class="bar left">
					{#if r.bidSize}
						<div class="fill" style:width={pct(r.bidSize)}>
							{#each r.bids as b (b.seat_id)}<i class={{ forced: b.forced }} style:flex-grow={b.size} style:--c={seatColor(b.seat_id)}></i>{/each}
						</div>
					{/if}
				</div>
				<div class={['price', 'num', { bid: r.bidSize > 0, ask: r.askSize > 0, last: r.last }]}>
					{r.price}
				</div>
				<div class="bar right">
					{#if r.askSize}
						<div class="fill" style:width={pct(r.askSize)}>
							{#each r.asks as b (b.seat_id)}<i class={{ forced: b.forced }} style:flex-grow={b.size} style:--c={seatColor(b.seat_id)}></i>{/each}
						</div>
					{/if}
				</div>
				<div class="who right">
					{#each r.asks.slice(0, 1) as b (b.seat_id)}
						<span class="nm" style:color={seatColor(b.seat_id)}>{short(b.seat_id)}</span><span class="sz num" style:color={seatColor(b.seat_id)}>{b.size}{b.forced ? '★' : ''}</span>
					{/each}
					{#if r.asks.length > 1}<span class="more">+{r.asks.length - 1} more</span>{/if}
				</div>
			</div>
		{/each}
		{#if ladder.rows.length && ladder.sumAt === ladder.rows.length}
			<div class="sumline"><span class="pill">True sum <b class="num">{sum}</b></span></div>
		{/if}
	</div>
	<footer>
		<span><i class="key forced"></i>★ forced quote</span>
		<span><i class="key wrong"></i>wrong side of the true sum</span>
	</footer>
</section>

<style>
	.ladder {
		display: grid;
		grid-template-rows: auto auto minmax(0, 1fr) auto;
		gap: 0.2rem;
		width: 100%;
		max-width: 44rem;
		height: 100%;
		min-height: 0;
		padding: 0.5rem 0.75rem 0.4rem;
		border-radius: 14px;
		background: rgba(4, 22, 14, 0.55);
		border: 1px solid rgba(255, 255, 255, 0.08);
		color: #e8edf3;
	}
	header {
		display: flex;
		align-items: baseline;
		gap: 0.9rem;
		min-width: 0;
	}
	.title {
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: #b7e4c7;
	}
	.meta {
		font-size: 0.76rem;
		color: #9fb3a8;
		white-space: nowrap;
	}
	.meta b {
		color: #fff;
		font-size: 0.9rem;
	}
	.range {
		margin-left: auto;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 2fr) 3.4rem minmax(0, 2fr);
		font-size: 0.62rem;
		font-weight: 750;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: #7fa08f;
	}
	.cb {
		text-align: right;
		padding-right: 0.4rem;
		color: #7ee2a8;
	}
	.cp {
		text-align: center;
	}
	.ca {
		padding-left: 0.4rem;
		color: #ff9d94;
	}
	.rows {
		position: relative;
		display: flex;
		flex-direction: column;
		justify-content: safe center;
		gap: 2px;
		min-height: 0;
		overflow: hidden;
	}
	.row {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) 3.4rem minmax(0, 1fr) minmax(0, 1fr);
		align-items: center;
		height: 1.3rem;
		flex: none;
	}
	.who {
		display: flex;
		gap: 0.4rem;
		font-size: 0.7rem;
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		min-width: 0;
	}
	.who.left {
		justify-content: flex-end;
		padding-right: 0.35rem;
	}
	.who.right {
		padding-left: 0.35rem;
	}
	.who span {
		filter: brightness(1.25);
		flex: none;
	}
	/* The name gives way first, so the size and the count stay readable. */
	.who .nm {
		flex: 0 1 auto;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.who .sz {
		margin-left: -0.15rem;
	}
	.more {
		color: #9fb3a8;
	}
	.bar {
		display: flex;
		height: 0.95rem;
		min-width: 0;
	}
	.bar.left {
		justify-content: flex-end;
	}
	.fill {
		display: flex;
		gap: 1px;
		height: 100%;
		transition: width 0.3s ease;
	}
	.left .fill {
		flex-direction: row-reverse;
	}
	.fill i {
		display: block;
		min-width: 3px;
		height: 100%;
		background: var(--c);
		border-radius: 2px;
	}
	.fill i.forced {
		background: repeating-linear-gradient(135deg, var(--c) 0 4px, color-mix(in srgb, var(--c) 45%, #000) 4px 7px);
		box-shadow: inset 0 0 0 1px #ffd866;
	}
	.price {
		text-align: center;
		font-weight: 800;
		font-size: 0.9rem;
		border-radius: 4px;
		margin: 0 3px;
		color: #c9d6cf;
	}
	.price.bid {
		color: #7ee2a8;
	}
	.price.ask {
		color: #ff9d94;
	}
	.price.last {
		box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.5);
	}
	.row.wrong .price {
		background: rgba(200, 40, 40, 0.45);
		box-shadow: inset 0 0 0 1px #ff5a4f;
		color: #fff;
	}
	.row.wrong .fill {
		outline: 1.5px solid #ff5a4f;
		outline-offset: 1px;
		border-radius: 2px;
	}
	.row.onsum .price {
		background: var(--gold);
		color: var(--gold-ink);
	}
	.sumline {
		position: relative;
		flex: none;
		height: 0;
		/* Room for the pill above and below, so it never covers a price. */
		margin: 0.78rem 0;
		border-top: 2px solid var(--gold);
		box-shadow: 0 0 12px rgba(245, 197, 66, 0.6);
	}
	.sumline.solo {
		margin: 1.2rem 0 0.8rem;
	}
	.pill {
		position: absolute;
		left: 50%;
		top: -0.72rem;
		translate: -50% 0;
		padding: 0.05rem 0.6rem;
		border-radius: 999px;
		background: var(--gold);
		color: var(--gold-ink);
		font-size: 0.7rem;
		font-weight: 900;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		white-space: nowrap;
		box-shadow: 0 2px 10px rgba(0, 0, 0, 0.5);
	}
	.pill b {
		font-size: 0.95rem;
		letter-spacing: 0;
	}
	.empty {
		margin: 0;
		text-align: center;
		color: #a9c2b5;
		font-size: 0.9rem;
	}
	footer {
		display: flex;
		justify-content: center;
		gap: 1.2rem;
		font-size: 0.66rem;
		color: #8fa99b;
	}
	.key {
		display: inline-block;
		width: 0.9rem;
		height: 0.55rem;
		margin-right: 0.3rem;
		border-radius: 2px;
		vertical-align: 0;
	}
	.key.forced {
		background: repeating-linear-gradient(135deg, #8cc8ff 0 3px, #2b4a66 3px 5px);
		box-shadow: inset 0 0 0 1px #ffd866;
	}
	.key.wrong {
		background: #8f1d1d;
		box-shadow: 0 0 0 1px #ff5a4f;
	}
	/* Phone width leaves no room for names: the seat colour and the size carry it. */
	@container ts (max-width: 520px) {
		.who .nm,
		.more {
			display: none;
		}
	}
</style>
