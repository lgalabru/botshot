<script lang="ts">
	// Announced changes with their countdowns, soonest first. A row the desk's own scout reported
	// carries the detail and a SCOUT tag: private to that desk's console and the organizer.
	import { fly } from 'svelte/transition';
	import { prefersReducedMotion } from 'svelte/motion';
	import type { ComingRow } from './view.ts';
	import { kindWord, secs } from './view.ts';

	let { rows, over = false, max = 6 }: { rows: ComingRow[]; over?: boolean; max?: number } = $props();

	const shown = $derived(rows.slice(0, max));
</script>

{#if over}
	<p class="empty">The schedule is opened in the record.</p>
{:else if !shown.length}
	<p class="empty">Nothing announced. Changes are warned before they land.</p>
{:else}
	<ul class="list">
		{#each shown as r (r.key)}
			<li class={[r.kind, { soon: r.inMs <= 5000, scout: r.scout }]} in:fly={{ x: 24, duration: prefersReducedMotion.current ? 0 : 300 }}>
				<span class="kind">{kindWord(r.kind)}</span>
				<span class="target">{r.target}</span>
				{#if r.scout}<span class="tag" title="Your scout's report: other desks see only the public warning">scout</span>{/if}
				<span class="in num">{secs(r.inMs)}</span>
				{#if r.detail}<span class="detail">{r.detail}</span>{/if}
			</li>
		{/each}
		{#if rows.length > max}<li class="more">+{rows.length - max} more</li>{/if}
	</ul>
{/if}

<style>
	.list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.2rem;
		align-content: start;
		min-height: 0;
		overflow: hidden;
	}
	li {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto auto;
		align-items: center;
		gap: 0.35rem;
		padding: 0.18rem 0.4rem;
		border-radius: 6px;
		background: color-mix(in srgb, var(--k, var(--warn)) 10%, transparent);
		border-left: 3px solid var(--k, var(--warn));
	}
	li.halt {
		--k: var(--down);
	}
	li.listing {
		--k: var(--up);
	}
	li.vol_shift {
		--k: #c58cff;
	}
	li.trend_turn {
		--k: var(--info, #4c9aff);
	}
	li.decouple {
		--k: var(--warn);
	}
	li.soon {
		animation: pulse 1s ease-in-out infinite alternate;
	}
	.kind {
		font-size: 0.64rem;
		font-weight: 900;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--k);
		white-space: nowrap;
	}
	.target {
		font-weight: 850;
		font-size: 0.85rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.tag {
		font-size: 0.58rem;
		font-weight: 900;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		padding: 0.02rem 0.3rem;
		border-radius: 4px;
		background: var(--gold);
		color: #1a1300;
	}
	.in {
		font-weight: 850;
		font-size: 0.9rem;
		font-variant-numeric: tabular-nums;
		grid-column: 4;
	}
	.detail {
		grid-column: 1 / -1;
		font-size: 0.68rem;
		color: var(--text-2);
	}
	.more,
	.empty {
		font-size: 0.68rem;
		color: var(--text-3);
		background: none;
		border: none;
		margin: 0;
	}
	@keyframes pulse {
		from {
			background: color-mix(in srgb, var(--k) 10%, transparent);
		}
		to {
			background: color-mix(in srgb, var(--k) 28%, transparent);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		li.soon {
			animation: none;
			background: color-mix(in srgb, var(--k) 22%, transparent);
		}
	}
</style>
