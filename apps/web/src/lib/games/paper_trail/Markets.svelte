<script lang="ts">
	// The six tokens: price, move this round, a sparkline since the round opened, and the story
	// that broke on it if one did.
	import Sparkline from '../../show/Sparkline.svelte';
	import TickNumber from '../../show/TickNumber.svelte';
	import type { PtPublic } from './types.ts';
	import { jumpText, pct, price, SHORT, sparkFor, type PricePoint } from './view.ts';

	let { pub, points, since, over }: { pub: PtPublic; points: PricePoint[]; since: number; over: boolean } = $props();
</script>

<section class="markets" aria-label="The six tokens">
	{#each pub.companies as co, c (co.ticker)}
		{@const values = sparkFor(points, c, since, co.price)}
		{@const color = co.change_pct > 0 ? 'var(--up)' : co.change_pct < 0 ? 'var(--down)' : 'var(--text-3)'}
		<article class={{ broke: co.story != null }}>
			<div class="head">
				<b class="tk">{co.ticker}</b>
				<span class="nm">{co.name}</span>
			</div>
			<div class="px">
				<span class="p num"><TickNumber value={co.price} format={price} duration={400} /></span>
				<span class="ch num" style:color>{pct(co.change_pct)}</span>
			</div>
			<div class="sp"><Sparkline {values} width={220} height={38} color={co.story ? 'var(--pt-red)' : color} label="{co.ticker} since the round opened" /></div>
			{#if co.story}
				<span class="story">Broke · {SHORT[co.story.event]} {jumpText(co.story.jump_pct)}</span>
			{:else}
				<span class="vol num">{over ? 'closed' : `${Math.round(co.volume).toLocaleString('en-US')} lots traded`}</span>
			{/if}
		</article>
	{/each}
</section>

<style>
	.markets {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		grid-template-rows: repeat(3, minmax(0, 1fr));
		gap: 0.5rem;
		min-height: 0;
		min-width: 0;
	}
	article {
		position: relative;
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		grid-template-rows: auto auto minmax(0, 1fr);
		gap: 0.1rem 0.6rem;
		padding: 0.55rem 0.7rem;
		border-radius: var(--radius-sm);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
		min-height: 0;
		overflow: hidden;
	}
	article.broke {
		border-color: var(--pt-red);
		background: linear-gradient(135deg, color-mix(in srgb, var(--pt-red) 16%, var(--stage-panel)), var(--stage-panel) 60%);
	}
	.head {
		display: flex;
		align-items: baseline;
		gap: 0.45rem;
		min-width: 0;
	}
	.tk {
		font-family: var(--display);
		font-size: 1.15rem;
		font-weight: 900;
		letter-spacing: 0.04em;
	}
	.nm {
		font-size: 0.74rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.px {
		grid-column: 2;
		grid-row: 1 / span 2;
		display: grid;
		justify-items: end;
		align-content: start;
	}
	.p {
		font-family: var(--display);
		font-size: 1.45rem;
		font-weight: 900;
		line-height: 1.05;
	}
	.ch {
		font-size: 0.85rem;
		font-weight: 800;
	}
	.sp {
		grid-column: 1 / -1;
		grid-row: 3;
		align-self: end;
		min-width: 0;
		overflow: hidden;
	}
	.sp :global(svg) {
		width: 100%;
		height: 38px;
	}
	.vol,
	.story {
		grid-column: 1;
		grid-row: 2;
		font-size: 0.7rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.story {
		color: #ffb4b0;
		font-weight: 900;
		letter-spacing: 0.06em;
		text-transform: uppercase;
	}
</style>
