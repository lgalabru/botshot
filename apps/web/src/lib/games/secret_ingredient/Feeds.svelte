<script lang="ts">
	// The ten feeds A to J as named sparklines, the value now beside each. Once the ingredient is
	// opened, the feeds it used are marked with what they did.
	import Sparkline from '../../show/Sparkline.svelte';
	import type { Card } from './types.ts';
	import { feedNames, type FeedRow } from './view.ts';

	let {
		rows,
		card,
		now,
		used = {}
	}: {
		rows: FeedRow[];
		card: Card | null;
		/** This step's values, A to J. */
		now: number[];
		/** Feeds the opened ingredient used, by letter: "lead", "pair", "decoy". */
		used?: Record<string, string>;
	} = $props();

	// The sparkline is drawn at its cell's width; all cells are the same width.
	let width = $state(120);

	const names = $derived(feedNames(card));
	const recent = $derived(rows.slice(-240));
	const series = $derived(names.map((_, i) => recent.map((r) => r[i + 1] ?? 0)));
</script>

<section class="feeds" aria-label="The ten feeds">
	<h3>Feeds <span class="sub">{recent.length > 1 ? `now, and the last ${recent.length} steps seen` : 'now, against zero'}</span></h3>
	<ol>
		{#each names as f, i (f.id)}
			{@const v = now[i] ?? null}
			<li class={{ used: used[f.id] && used[f.id] !== 'decoy', decoy: used[f.id] === 'decoy' }}>
				<span class="id">{f.id}</span>
				<span class="nm" title={f.name}>{f.name}</span>
				<span class="v num">{v == null ? '' : `${v < 0 ? '−' : '+'}${Math.abs(v).toFixed(2)}`}</span>
				<!-- The value now against zero, three units each way: it reads the same on a page that
				     has seen no history (a late join, a seek). -->
				<span class="gauge" aria-hidden="true">
					{#if v != null}<i class={{ neg: v < 0 }} style:left="{50 + Math.min(0, Math.max(-3, v)) * (50 / 3)}%" style:width="{(Math.min(3, Math.abs(v)) * 50) / 3}%"></i>{/if}
				</span>
				<span class="sp" bind:clientWidth={null, (cw) => { if (i === 0 && cw != null && cw > 0) width = cw; }}><Sparkline values={series[i]} {width} height={22} color={used[f.id] && used[f.id] !== 'decoy' ? 'var(--gold)' : 'var(--si-service)'} label={null} /></span>
				{#if used[f.id]}<span class="u">{used[f.id]}</span>{/if}
			</li>
		{/each}
	</ol>
</section>

<style>
	.feeds {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.25rem;
		padding: 0.45rem 0.6rem 0.4rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
		min-height: 0;
		overflow: hidden;
	}
	h3 {
		margin: 0;
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.sub {
		margin-left: 0.4rem;
		font-size: 0.68rem;
		letter-spacing: 0.02em;
		text-transform: none;
		color: var(--text-3);
		font-weight: 650;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(5, minmax(0, 1fr));
		grid-auto-rows: minmax(0, 1fr);
		gap: 0.3rem 0.6rem;
		min-height: 0;
	}
	li {
		position: relative;
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		grid-template-rows: auto auto minmax(0, 1fr);
		column-gap: 0.35rem;
		row-gap: 0.15rem;
		align-items: center;
		padding: 0.2rem 0.35rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		min-width: 0;
		overflow: hidden;
	}
	li.used {
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--gold) 60%, transparent);
	}
	li.decoy {
		opacity: 0.75;
	}
	.id {
		font-weight: 900;
		color: var(--si-service);
		font-size: 0.82rem;
	}
	.used .id {
		color: var(--gold);
	}
	.nm {
		font-size: 0.74rem;
		font-weight: 700;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.v {
		font-size: 0.74rem;
		color: var(--text-2);
	}
	.sp {
		grid-column: 1 / -1;
		display: grid;
		min-width: 0;
		overflow: hidden;
	}
	.gauge {
		grid-column: 1 / -1;
		position: relative;
		height: 3px;
		border-radius: 2px;
		background: linear-gradient(90deg, transparent calc(50% - 0.5px), var(--text-3) calc(50% - 0.5px) calc(50% + 0.5px), transparent calc(50% + 0.5px)), var(--surface-3);
	}
	.gauge i {
		position: absolute;
		top: 0;
		bottom: 0;
		background: var(--si-service);
		transition: left 0.25s, width 0.25s;
	}
	.gauge i.neg {
		background: var(--down);
	}
	.used .gauge i {
		background: var(--gold);
	}
	@media (prefers-reduced-motion: reduce) {
		.gauge i {
			transition: none;
		}
	}
	.u {
		position: absolute;
		right: 0.3rem;
		bottom: 0.15rem;
		font-size: 0.6rem;
		font-weight: 900;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--gold);
		/* It sits over the sparkline: a backing keeps it readable where the line runs through. */
		padding: 0 0.25rem;
		border-radius: 0.2rem;
		background: color-mix(in srgb, var(--surface) 88%, transparent);
	}
	.decoy .u {
		color: var(--text-3);
	}
	@container si (max-width: 700px) {
		ol {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
</style>
