<script lang="ts">
	// This hand's trades, newest first: price and size, who bought from whom, and what the buyer
	// makes at the true sum, so a trade on the wrong side of the truth stands out.
	import { prefersReducedMotion } from 'svelte/motion';
	import { fly } from 'svelte/transition';
	import { seatColor } from '../../show/seats.ts';
	import { signedChips, type TapeRow } from './view.ts';

	let { rows, seatName, hand }: { rows: TapeRow[]; seatName: (id: string | null) => string; hand: number } = $props();
</script>

<section class="tape" aria-label="Trades this hand">
	<header>
		<h3>Tape</h3>
		<span class="sub">hand {hand || '—'} · buyer ← seller · buyer at the true sum</span>
	</header>
	<ol>
		{#each rows as t (t.id)}
			<li in:fly={{ x: -14, duration: prefersReducedMotion.current ? 0 : 220 }}>
				<span class={['px', 'num', t.aggressor]}>{t.price}</span>
				<span class="sz num">×{t.size}</span>
				<span class="who">
					<span class="n" style:color={seatColor(t.buyer)}>{seatName(t.buyer)}</span>
					<span class="arrow">←</span>
					<span class="n" style:color={seatColor(t.seller)}>{seatName(t.seller)}</span>
				</span>
				{#if t.buyerPnl != null}
					<span class={['pnl', 'num', t.buyerPnl > 0 ? 'up' : t.buyerPnl < 0 ? 'down' : '']}>{signedChips(t.buyerPnl)}</span>
				{/if}
			</li>
		{:else}
			<li class="none">No trades yet this hand.</li>
		{/each}
	</ol>
</section>

<style>
	.tape {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.35rem;
		min-height: 0;
		padding: 0.55rem 0.7rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
	}
	header {
		display: flex;
		align-items: baseline;
		gap: 0.6rem;
		min-width: 0;
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.sub {
		font-size: 0.68rem;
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
		align-content: start;
		gap: 0.15rem;
		min-height: 0;
		overflow: hidden;
	}
	li {
		display: grid;
		grid-template-columns: 2.1rem 2rem minmax(0, 1fr) 2.8rem;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.8rem;
		padding: 0.1rem 0.3rem;
		border-radius: 4px;
		background: color-mix(in srgb, var(--text) 3%, transparent);
	}
	.px {
		font-weight: 850;
		font-size: 0.95rem;
	}
	.px.buy {
		color: var(--up);
	}
	.px.sell {
		color: #ff8a80;
	}
	.sz {
		color: var(--text-2);
	}
	.who {
		display: flex;
		gap: 0.3rem;
		min-width: 0;
		white-space: nowrap;
	}
	.n {
		font-weight: 700;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
		flex: 0 1 auto;
		/* Two long names share the line evenly instead of the buyer taking it all. */
		max-width: calc(50% - 0.6rem);
		filter: brightness(1.15);
	}
	.arrow {
		color: var(--text-3);
		flex: none;
	}
	.pnl {
		text-align: right;
		font-weight: 800;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: #ff8a80;
	}
	.none {
		display: block;
		color: var(--text-3);
		background: none;
	}
</style>
