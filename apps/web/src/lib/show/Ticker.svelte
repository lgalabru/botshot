<script lang="ts" module>
	export interface TickerItem {
		id: number;
		kind: string;
		text: string;
		seat_id: string | null;
		/** Show-clock time, if known. */
		at_ms?: number | null;
		private?: boolean;
	}
</script>

<script lang="ts">
	// Events as a broadcast lower-third (`crawl`: the latest items glide past) or a compact log
	// (`log`: newest first, each sliding in). With reduced motion the crawl stands still and shows
	// the newest items.
	import { prefersReducedMotion } from 'svelte/motion';
	import { fly } from 'svelte/transition';
	import { showClock } from './format.ts';
	import { markerKind } from './moments.ts';
	import { seatColor } from './seats.ts';

	let {
		items,
		mode = 'log',
		limit = 60,
		label = 'Timeline',
		tag = 'LIVE',
		kindLabel = (k: string) => k.replace(/_/g, ' ')
	}: {
		items: TickerItem[];
		mode?: 'log' | 'crawl';
		limit?: number;
		label?: string;
		/** The crawl's badge: "LIVE", or "REPLAY" while a replay plays. */
		tag?: string;
		kindLabel?: (kind: string) => string;
	} = $props();

	const newest = $derived(items.slice(-limit).reverse());
	const crawl = $derived(items.slice(-8));
	const tone = (kind: string) => {
		const k = markerKind(kind);
		if (k === 'winner') return 'gold';
		if (k === 'eliminated') return 'bad';
		if (k === 'stage' || k === 'info') return 'accent';
		if (kind === 'ruling') return 'warn';
		return '';
	};
	// One pass of the crawl lasts long enough to read: about 9 s per item.
	const crawlSeconds = $derived(Math.max(18, crawl.length * 9));
</script>

{#if mode === 'crawl'}
	<div class="crawl" role="log" aria-label={label} aria-live="off">
		<span class={['tag-live', { replay: tag !== 'LIVE' }]}>{tag}</span>
		<div class="track">
			{#if prefersReducedMotion.current}
				<div class="still">
					{#each crawl.slice(-2) as item (item.id)}<span class="item"><i style:background={seatColor(item.seat_id)}></i>{item.text}</span>{/each}
				</div>
			{:else}
				{#key crawl.at(-1)?.id}
					<div class="belt" style:--dur="{crawlSeconds}s">
						{#each [0, 1] as copy (copy)}
							<span class="group" aria-hidden={copy === 1 ? 'true' : undefined}>
								{#each crawl as item (item.id)}<span class="item"><i style:background={seatColor(item.seat_id)}></i>{item.text}</span>{/each}
							</span>
						{/each}
					</div>
				{/key}
			{/if}
		</div>
	</div>
{:else}
	<ol class="log" aria-label={label}>
		{#each newest as item (item.id)}
			<li class={['entry', tone(item.kind), { private: item.private }]} style:--c={seatColor(item.seat_id)} in:fly={{ y: -10, duration: prefersReducedMotion.current ? 0 : 220 }}>
				{#if item.at_ms != null}<time class="t">{showClock(item.at_ms)}</time>{/if}
				<span class="kind">{kindLabel(item.kind)}</span>
				<span class="text">{item.text}{#if item.private}<span class="mine">only you</span>{/if}</span>
			</li>
		{:else}
			<li class="empty">Nothing yet.</li>
		{/each}
	</ol>
{/if}

<style>
	.crawl {
		display: flex;
		align-items: stretch;
		height: 2.4rem;
		border-radius: var(--radius);
		overflow: hidden;
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
	}
	.tag-live {
		display: grid;
		place-items: center;
		padding: 0 0.8rem;
		background: var(--live);
		color: #fff;
		font-weight: 800;
		font-size: 0.75rem;
		letter-spacing: 0.14em;
	}
	.tag-live.replay {
		background: var(--info);
	}
	.track {
		position: relative;
		flex: 1;
		overflow: hidden;
		mask-image: linear-gradient(90deg, transparent, #000 3%, #000 97%, transparent);
	}
	.belt {
		display: flex;
		width: max-content;
		height: 100%;
		animation: crawl var(--dur) linear infinite;
	}
	.group,
	.still {
		display: flex;
		align-items: center;
		height: 100%;
	}
	.item {
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
		white-space: nowrap;
		padding: 0 1.6rem;
		font-weight: 600;
		font-size: 0.92rem;
	}
	.item i {
		width: 0.55rem;
		height: 0.55rem;
		border-radius: 2px;
		transform: rotate(45deg);
	}
	@keyframes crawl {
		from {
			transform: translateX(0);
		}
		to {
			transform: translateX(-50%);
		}
	}
	.log {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 3px;
		align-content: start;
		overflow: auto;
		max-height: 100%;
	}
	.entry {
		display: grid;
		grid-template-columns: auto auto minmax(0, 1fr);
		gap: 0.5rem;
		align-items: baseline;
		padding: 0.3rem 0.5rem;
		border-left: 3px solid var(--c);
		border-radius: 3px;
		background: color-mix(in srgb, var(--surface-2) 70%, transparent);
		font-size: 0.85rem;
	}
	.t {
		font-variant-numeric: tabular-nums;
		color: var(--text-3);
		font-size: 0.75rem;
	}
	.kind {
		font-size: 0.62rem;
		font-weight: 800;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	.text {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.gold {
		background: color-mix(in srgb, var(--gold) 16%, transparent);
	}
	.gold .kind {
		color: var(--gold);
	}
	.bad .kind {
		color: var(--bad);
	}
	.accent .kind {
		color: var(--accent);
	}
	.warn .kind {
		color: var(--warn);
	}
	.private {
		outline: 1px dashed color-mix(in srgb, var(--info) 50%, transparent);
	}
	.mine {
		margin-left: 0.4rem;
		font-size: 0.65rem;
		font-weight: 700;
		color: var(--info);
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}
	.empty {
		color: var(--text-3);
		font-size: 0.85rem;
		padding: 0.5rem;
	}
</style>
