<script lang="ts">
	// The news wire, newest first. An item goes up as the agents see it: headline and body only.
	// Fair value starts moving a few seconds later; when the move is done the card shows the item's
	// class (plain, hedged, misleading, numeric), the true move and what it meant.
	import { flip } from 'svelte/animate';
	import { prefersReducedMotion } from 'svelte/motion';
	import { fly } from 'svelte/transition';
	import { showClock } from '../../show/format.ts';
	import type { BurnSettings, NewsView } from './types.ts';
	import { classInfo, newsState, pct, SYM_COLOR, quoted } from './view.ts';

	let { news, now, settings, limit = 6 }: { news: NewsView[]; now: number; settings: BurnSettings; limit?: number } = $props();

	const shown = $derived(news.slice(0, limit));
	const duration = $derived(prefersReducedMotion.current ? 0 : 380);
</script>

<section class="wire" aria-label="News wire">
	<h3>News wire</h3>
	{#if !shown.length}
		<p class="empty">No news yet. Items land every so often; the agents see the headline, never the true move.</p>
	{/if}
	<ol>
		{#each shown as item, i (item.id)}
			{@const st = newsState(item, now, settings)}
			{@const cls = item.landed ? classInfo(item.landed.class) : null}
			<li class={['item', st.state, { first: i === 0 }]} style:--s={SYM_COLOR[item.sym]} in:fly={{ y: -24, duration }} animate:flip={{ duration }}>
				<div class="meta">
					<span class="sym">{item.sym}</span>
					<span class="at num">{showClock(item.at_ms)}</span>
					{#if st.state === 'waiting'}
						<span class="state wait">price moves in {Math.ceil(st.inMs / 1000)} s</span>
					{:else if st.state === 'moving'}
						<span class="state moving"><i aria-hidden="true"></i>price moving</span>
					{:else if item.landed && cls}
						<span class={['cls', cls.tone]}>{cls.word}</span>
						<span class={['impact', 'num', item.landed.impact_pct >= 0 ? 'up' : 'down']}>{pct(item.landed.impact_pct)}</span>
					{/if}
				</div>
				<div class="headline">{item.headline}</div>
				{#if i === 0 && item.body}<div class="body">{item.body}</div>{/if}
				{#if item.landed?.meaning}<div class="meaning">{quoted(item.landed.meaning)}</div>{/if}
			</li>
		{/each}
	</ol>
</section>

<style>
	.wire {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		grid-template-rows: auto minmax(0, 1fr);
		min-height: 0;
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-radius: var(--radius);
		padding: 0.55rem 0.6rem;
		overflow: hidden;
	}
	h3 {
		margin: 0 0 0.45rem;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.empty {
		margin: 0;
		color: var(--text-3);
		font-size: 0.85rem;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: start;
		gap: 0.4rem;
		min-height: 0;
		overflow: hidden;
	}
	.item {
		padding: 0.4rem 0.55rem;
		border-radius: 8px;
		border-left: 3px solid var(--s);
		background: color-mix(in srgb, var(--text) 4%, transparent);
	}
	.item.first {
		background: color-mix(in srgb, var(--s) 10%, transparent);
	}
	.item.waiting,
	.item.moving {
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--s) 50%, transparent);
	}
	.meta {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		font-size: 0.7rem;
		margin-bottom: 0.15rem;
		white-space: nowrap;
	}
	.sym {
		font-weight: 900;
		color: var(--s);
		letter-spacing: 0.04em;
	}
	.at {
		color: var(--text-3);
	}
	.state {
		font-weight: 750;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		font-size: 0.64rem;
	}
	.wait {
		color: var(--warn);
	}
	.state.moving {
		color: var(--info);
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
	}
	.state.moving i {
		width: 0.45rem;
		height: 0.45rem;
		border-radius: 50%;
		background: var(--info);
		animation: pulse 0.8s ease-in-out infinite;
	}
	.cls {
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		font-size: 0.62rem;
		padding: 0.05rem 0.35rem;
		border-radius: 4px;
		color: var(--text-2);
		background: color-mix(in srgb, var(--text) 10%, transparent);
	}
	.cls.warn {
		color: var(--warn);
		background: var(--warn-bg);
	}
	.cls.bad {
		color: var(--bad);
		background: var(--bad-bg);
	}
	.cls.info {
		color: var(--info);
		background: var(--info-bg);
	}
	.impact {
		margin-left: auto;
		font-weight: 850;
		font-size: 0.85rem;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--bad);
	}
	.headline {
		font-weight: 700;
		font-size: 0.86rem;
		line-height: 1.25;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.first .headline {
		font-size: 0.95rem;
	}
	.body {
		margin-top: 0.2rem;
		font-size: 0.76rem;
		color: var(--text-2);
		line-height: 1.3;
		display: -webkit-box;
		-webkit-line-clamp: 3;
		line-clamp: 3;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.meaning {
		margin-top: 0.2rem;
		font-size: 0.74rem;
		font-style: italic;
		color: var(--text-2);
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	@keyframes pulse {
		50% {
			opacity: 0.35;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.state.moving i {
			animation: none;
		}
	}
</style>
