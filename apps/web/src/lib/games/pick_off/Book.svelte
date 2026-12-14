<script lang="ts">
	// The book: the makers are the only liquidity, so each price level shows who rests there, in
	// their seat colours, with their sizes. Fills in the last two seconds light the level and the
	// maker they hit, so a swarm reads as lightning on the softest maker. The reference line runs
	// through the middle; under it, every maker missing from a side and why (full, pulled, far).
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import { px, shortName, type AwayChip, type BookRow, type BookView } from './view.ts';

	let {
		book,
		seatName,
		over = false,
		levels = 6
	}: {
		book: BookView;
		seatName: (id: string | null) => string;
		over?: boolean;
		/** Rows a side, so the panel does not change height as levels come and go. */
		levels?: number;
	} = $props();

	const pad = (rows: BookRow[], top: boolean): (BookRow | null)[] => {
		const blanks: null[] = Array.from({ length: Math.max(0, levels - rows.length) }, () => null);
		return top ? [...blanks, ...rows.slice(-levels)] : [...rows.slice(0, levels), ...blanks];
	};
	const asks = $derived(pad(book.asks, true));
	const bids = $derived(pad(book.bids, false));
	const chipText = (c: AwayChip) => (c.why === 'full' ? 'FULL' : c.why === 'none' ? 'no quote' : c.why === 'pulled' ? `pulled ${px(c.price)}` : px(c.price));
</script>

<section class={['book', { over }]} aria-label="The order book">
	<header>
		<h3>Book <span class="sub">every quote is a maker's</span></h3>
		<span class="legend"><i class="bolt">⚡</i> filled in the last 2 s</span>
	</header>
	<div class="ladder" style:--levels={levels}>
		{#each asks as r, i (`a${i}`)}
			{@render level(r, 'ask')}
		{/each}
		{@render away('ask')}
		<div class="refline">
			<span class="reflabel">ref <b class="num">{px(book.ref)}</b></span>
			<span class="rule"></span>
			<span class="spread num">{book.spreadTicks != null ? `spread ${book.spreadTicks} tick${book.spreadTicks === 1 ? '' : 's'}` : 'one side empty'}</span>
		</div>
		{@render away('bid')}
		{#each bids as r, i (`b${i}`)}
			{@render level(r, 'bid')}
		{/each}
	</div>
</section>

{#snippet away(sd: 'bid' | 'ask')}
	{@const chips = book.away[sd]}
	<div class={['away', sd]}>
		<span class="aw">{sd === 'ask' ? 'asks away' : 'bids away'}</span>
		{#each chips.slice(0, 2) as c (c.seat_id)}
			<span class={['chip', c.why]} style:--c={seatColor(c.seat_id)} title="{seatName(c.seat_id)}: {chipText(c)}">
				<SeatAvatar seatId={c.seat_id} size={13} />
				<span class="cn">{shortName(seatName(c.seat_id), 8)}</span>
				<span class="cw num">{chipText(c)}</span>
			</span>
		{:else}
			<span class="none">every maker is in the ladder</span>
		{/each}
		{#if chips.length > 2}<span class="more num">+{chips.length - 2}</span>{/if}
	</div>
{/snippet}

{#snippet level(r: BookRow | null, side: 'bid' | 'ask')}
	{#if r}
		<div class={['lvl', side, { best: r.best, struck: r.hit > 0 && !over }]}>
			<span class="price num">{px(r.price)}</span>
			<span class="size num">{r.size}</span>
			<span class="track">
				{#each r.segs as s (s.seat_id)}
					{@const share = s.size / book.scale}
					<span
						class={['seg', { hit: s.hit > 0 && !over, gone: s.size === 0 }]}
						style:--c={seatColor(s.seat_id)}
						style:flex-basis="{Math.max(share * 100, s.size === 0 ? 0 : 1.2)}%"
						title="{seatName(s.seat_id)}: {s.size} lots{s.hit ? `, ${s.hit} filled just now` : ''}"
					>
						{#if share >= 0.07 || s.hit > 0}<SeatAvatar seatId={s.seat_id} size={14} />{/if}
						{#if share >= 0.34}<span class="sn">{shortName(seatName(s.seat_id), 10)}</span>{/if}
						{#if share >= 0.17}<span class="ss num">{s.size}</span>{/if}
						{#if s.hit > 0 && !over}<span class="zap num">⚡{s.hit}</span>{/if}
					</span>
				{/each}
			</span>
		</div>
	{:else}
		<div class={['lvl', side, 'empty']}><span class="price">·</span></div>
	{/if}
{/snippet}

<style>
	.book {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.3rem;
		padding: 0.5rem 0.6rem 0.55rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
		overflow: hidden;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.5rem;
		min-width: 0;
	}
	/* In a narrow column the legend gives way before the title does. */
	.legend {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	.sub,
	.legend {
		font-size: 0.68rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
		white-space: nowrap;
	}
	.bolt {
		font-style: normal;
		color: var(--tip);
	}
	.ladder {
		display: grid;
		grid-template-rows: repeat(var(--levels), minmax(0, 1fr)) auto auto auto repeat(var(--levels), minmax(0, 1fr));
		gap: 2px;
		min-height: 0;
	}
	.lvl {
		position: relative;
		display: grid;
		grid-template-columns: 3.6rem 2.4rem minmax(0, 1fr);
		align-items: center;
		gap: 0.45rem;
		padding: 0 0.3rem;
		border-radius: 4px;
		min-height: 0;
		font-size: 0.86rem;
	}
	.lvl.ask {
		background: color-mix(in srgb, var(--down) 5%, transparent);
	}
	.lvl.bid {
		background: color-mix(in srgb, var(--up) 5%, transparent);
	}
	.lvl.empty {
		background: transparent;
	}
	.price {
		font-weight: 800;
		text-align: right;
	}
	.ask .price {
		color: color-mix(in srgb, var(--down) 80%, var(--text));
	}
	.bid .price {
		color: color-mix(in srgb, var(--up) 80%, var(--text));
	}
	.empty .price {
		color: var(--text-3);
		opacity: 0.4;
	}
	.best .price {
		font-size: 1rem;
	}
	.size {
		text-align: right;
		font-weight: 650;
		color: var(--text-2);
	}
	.track {
		display: flex;
		gap: 2px;
		height: 78%;
		min-width: 0;
	}
	.seg {
		display: flex;
		align-items: center;
		gap: 0.25rem;
		padding: 0 0.25rem;
		min-width: 0;
		overflow: hidden;
		border-radius: 3px;
		background: color-mix(in srgb, var(--c) 34%, var(--stage-panel));
		border-left: 3px solid var(--c);
		font-size: 0.72rem;
		font-weight: 750;
		color: var(--text);
		white-space: nowrap;
		flex-grow: 0;
		flex-shrink: 1;
		transition: flex-basis 0.35s ease;
	}
	.seg.gone {
		flex-basis: auto !important;
		background: transparent;
	}
	.sn {
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.ss {
		margin-left: auto;
		color: var(--text-2);
	}
	.zap {
		margin-left: auto;
		font-weight: 900;
		color: #1a1200;
		background: var(--tip);
		border-radius: 3px;
		padding: 0 0.2rem;
	}
	.seg.hit {
		background: color-mix(in srgb, var(--tip) 45%, color-mix(in srgb, var(--c) 40%, var(--stage-panel)));
		box-shadow: 0 0 0 1.5px var(--tip), 0 0 14px color-mix(in srgb, var(--tip) 70%, transparent);
		animation: strike 0.45s ease-out;
	}
	.lvl.struck::before {
		content: '';
		position: absolute;
		inset: 0;
		border-radius: 4px;
		background: linear-gradient(90deg, color-mix(in srgb, var(--tip) 30%, transparent), transparent 70%);
		pointer-events: none;
	}
	.refline {
		padding: 0.1rem 0.1rem;
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	.reflabel {
		font-size: 0.75rem;
		font-weight: 800;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--reference, var(--text-2));
		white-space: nowrap;
	}
	.reflabel b {
		font-size: 1rem;
		letter-spacing: 0;
		color: var(--text);
	}
	.rule {
		flex: 1;
		border-top: 2px dashed color-mix(in srgb, var(--text) 55%, transparent);
	}
	.spread {
		font-size: 0.72rem;
		font-weight: 700;
		color: var(--text-3);
		white-space: nowrap;
	}
	.away {
		display: flex;
		align-items: center;
		gap: 0.25rem;
		min-width: 0;
		overflow: hidden;
		padding: 0.1rem 0.1rem;
	}
	.aw {
		margin-right: 0.15rem;
		font-size: 0.6rem;
		font-weight: 850;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-3);
		white-space: nowrap;
	}
	.none {
		font-size: 0.7rem;
		color: var(--text-3);
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 0.2rem;
		padding: 0.05rem 0.3rem 0.05rem 0.15rem;
		border-radius: 99px;
		border: 1px dashed color-mix(in srgb, var(--c) 70%, transparent);
		font-size: 0.66rem;
		font-weight: 700;
		color: var(--text-2);
		white-space: nowrap;
		min-width: 0;
		flex-shrink: 1;
	}
	.cw {
		flex-shrink: 0;
	}
	.cn {
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.chip.full,
	.chip.pulled {
		border-style: solid;
		color: var(--text);
	}
	.chip.full .cw {
		color: var(--down);
		font-weight: 900;
	}
	.chip.pulled {
		background: color-mix(in srgb, var(--tip) 18%, transparent);
	}
	.chip.pulled .cw {
		color: var(--tip);
	}
	.more {
		flex-shrink: 0;
		font-size: 0.66rem;
		color: var(--text-3);
	}
	@keyframes strike {
		from {
			filter: brightness(2.2);
		}
		to {
			filter: none;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.seg {
			transition: none;
		}
		.seg.hit {
			animation: none;
		}
	}
</style>
