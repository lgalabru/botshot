<script lang="ts">
	// The hands so far, oldest on the left: the answer, where the price ended over the cut, the
	// pool and what it paid. Beside them, the answers' count so far against the bank's shares, so
	// a viewer sees the base rate build up.
	import type { Answer, Split } from './types.ts';
	import { ANSWER_COLORS, ANSWERS, ANSWER_WORDS, multipleText, shortChips, type HistoryTile } from './view.ts';

	let {
		tiles,
		prior,
		count,
		title = 'Hands so far'
	}: { tiles: HistoryTile[]; prior: Split; /** Every hand's answer so far. */ count: Split; title?: string } = $props();

	const n = $derived(count.down + count.between + count.up);
</script>

<section class="history" aria-label={title}>
	<div class="tally">
		<h3>{title}</h3>
		{#each ANSWERS as a (a)}
			<span class="t" style:--c={ANSWER_COLORS[a]}>
				<span class="k">{ANSWER_WORDS[a].short}</span>
				<b class="num">{count[a]}</b>
				<span class="p num">{n ? Math.round((count[a] * 100) / n) : 0} % <span class="bk">bank {prior[a]} %</span></span>
			</span>
		{/each}
	</div>
	<ol class="tiles">
		{#each tiles as t (t.hand)}
			<li class={['tile', t.answer]} style:--c={ANSWER_COLORS[t.answer]}>
				<span class="h"><span class="num">{t.hand}</span> <span class="a">{ANSWER_WORDS[t.answer].short}</span></span>
				<span class="r num">{t.ratioLabel}</span>
				<span class="m num">{t.multiple != null ? `paid ${multipleText(t.multiple)}` : 'rolled over'}</span>
				<span class="m num">pool {shortChips(t.pool)}</span>
			</li>
		{:else}
			<li class="none">No hand has paid out yet. Each hand's answer, how far the price moved and what the pool paid will line up here.</li>
		{/each}
	</ol>
</section>

<style>
	.history {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.3rem;
		padding: 0.45rem 0.65rem 0.5rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
		height: 6.6rem;
	}
	.tally {
		display: flex;
		align-items: baseline;
		gap: 1.1rem;
		min-width: 0;
		white-space: nowrap;
		overflow: hidden;
	}
	h3 {
		margin: 0;
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.t {
		display: inline-flex;
		align-items: baseline;
		gap: 0.3rem;
		font-size: 0.8rem;
	}
	.k {
		font-weight: 800;
		color: var(--c);
	}
	.p {
		font-size: 0.72rem;
		color: var(--text-2);
	}
	.bk {
		color: var(--text-3);
	}
	.tiles {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(10, minmax(0, 1fr));
		gap: 0.3rem;
		min-width: 0;
		min-height: 0;
	}
	.tile {
		display: grid;
		align-content: center;
		padding: 0.15rem 0.3rem;
		border-radius: 7px;
		background: color-mix(in srgb, var(--c) 12%, transparent);
		border-top: 3px solid var(--c);
		min-width: 0;
		animation: in 0.5s ease-out both;
	}
	.h {
		font-size: 0.66rem;
		letter-spacing: -0.01em;
		font-weight: 800;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.a {
		font-weight: 900;
		color: var(--c);
	}
	.r {
		font-weight: 850;
		font-size: 0.85rem;
		white-space: nowrap;
	}
	.m {
		font-size: 0.62rem;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.none {
		grid-column: 1 / -1;
		align-self: center;
		color: var(--text-3);
		font-size: 0.82rem;
	}
	@keyframes in {
		from {
			opacity: 0;
			transform: translateY(6px);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.tile {
			animation: none;
		}
	}
	@container lc (max-width: 760px) {
		.history {
			height: auto;
		}
		.tally {
			flex-wrap: wrap;
			white-space: normal;
			gap: 0.3rem 0.8rem;
		}
		.tally h3 {
			flex-basis: 100%;
		}
		.tiles {
			grid-template-columns: repeat(5, minmax(0, 1fr));
		}
		.tile {
			padding-block: 0.3rem;
		}
	}
</style>
