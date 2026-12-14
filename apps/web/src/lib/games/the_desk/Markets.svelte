<script lang="ts">
	// The twelve markets as tiles, grouped by sector, with each linked pair joined by a bar under
	// its two legs. The console makes the tiles, the pairs and the sector names buttons: a pick
	// for a hire or a move.
	import type { Json } from '../../api/types.ts';
	import MarketTile from './MarketTile.svelte';
	import type { MarketView, Upcoming } from './types.ts';
	import { markSpark, sectorGroups, tileState } from './view.ts';

	let {
		markets,
		upcoming,
		series,
		now,
		over,
		picked = null,
		mine = null,
		onpick = null,
		columns = 12
	}: {
		markets: MarketView[];
		upcoming: Upcoming[];
		series: Record<string, Json[]>;
		now: number;
		over: boolean;
		picked?: string | null;
		mine?: string | null;
		/** The console: a market, pair or sector was picked. */
		onpick?: ((target: string) => void) | null;
		columns?: 12 | 6;
	} = $props();

	const groups = $derived(sectorGroups(markets));
</script>

<section class={['markets', { six: columns === 6 }]} aria-label="Markets">
	{#each groups as g (g.sector)}
		{@const pair = g.markets.find((m) => m.pair)?.pair ?? null}
		{@const legs = pair ? pair.split('/') : []}
		{@const first = legs.length ? g.markets.findIndex((m) => m.sym === legs[0]) : -1}
		<div class="sector">
			{#if onpick}
				<button type="button" class={['sname', 'pick', { selected: picked === g.sector }]} aria-pressed={picked === g.sector} onclick={() => onpick?.(g.sector)} title="Pick the {g.sector} sector for a scout">{g.sector}</button>
			{:else}
				<span class="sname">{g.sector}</span>
			{/if}
			<div class="tiles">
				{#each g.markets as m (m.sym)}
					<MarketTile {m} state={tileState(m, upcoming, now)} spark={markSpark(series, m.sym)} {over} selected={picked === m.sym} {mine} onpick={onpick ? () => onpick?.(m.sym) : null} />
				{/each}
			</div>
			{#if pair && first >= 0}
				{#if onpick}
					<button type="button" class={['pairbar', 'pick', { selected: picked === pair }]} style:--from={first + 1} aria-pressed={picked === pair} onclick={() => onpick?.(pair)} title="Pick the {pair} pair for an arb">⇄ {pair} pair</button>
				{:else}
					<span class="pairbar" style:--from={first + 1} title="{legs[1]} follows {legs[0]}: a pair for an arb">⇄ {pair} linked</span>
				{/if}
			{/if}
		</div>
	{/each}
</section>

<style>
	.markets {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 0.45rem;
		min-height: 0;
		min-width: 0;
	}
	.markets.six {
		grid-template-columns: repeat(2, minmax(0, 1fr));
	}
	.sector {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		gap: 0.2rem;
		padding: 0.25rem 0.3rem 0.3rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
		min-height: 0;
	}
	.sname {
		justify-self: start;
		font-size: 0.62rem;
		font-weight: 900;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-3);
		background: none;
		border: none;
		padding: 0 0.2rem;
		font-family: inherit;
	}
	.tiles {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.25rem;
		min-height: 0;
	}
	.pairbar {
		grid-row: 3;
		justify-self: stretch;
		margin-left: calc((var(--from) - 1) * (100% + 0.25rem) / 3);
		width: calc((200% + 0.25rem) / 3);
		padding: 0.05rem 0.3rem;
		border-radius: 4px;
		border: 1px solid color-mix(in srgb, #7aa7ff 50%, transparent);
		background: color-mix(in srgb, #7aa7ff 14%, transparent);
		color: #9dbdff;
		font-size: 0.6rem;
		font-weight: 850;
		letter-spacing: 0.04em;
		text-align: center;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		font-family: inherit;
		box-sizing: border-box;
	}
	:global([data-theme='light']) .pairbar {
		color: #2a55b8;
	}
	.pick {
		cursor: pointer;
		border-radius: 4px;
	}
	.sname.pick {
		border: 1px solid var(--stage-line);
		color: var(--text-2);
	}
	.pick:hover {
		color: var(--text);
	}
	.pick.selected {
		outline: 2px solid var(--desk-accent);
		background: color-mix(in srgb, var(--desk-accent) 20%, transparent);
		color: var(--text);
	}
</style>
