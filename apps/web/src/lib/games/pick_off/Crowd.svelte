<script lang="ts">
	// The people, ranked by what they took out of the makers. A star marks anyone who has held a
	// tip before (never who holds one now); backfill bots are counted apart and never ranked.
	import type { CrowdView } from './types.ts';
	import { signedCredits } from './view.ts';

	let { crowd, myName = null, over = false }: { crowd: CrowdView; myName?: string | null; over?: boolean } = $props();
</script>

<section class="crowd" aria-label="The crowd, ranked by what they extracted">
	<header>
		<h3>Crowd</h3>
		<span class="counts num">
			<b>{crowd.joined}</b> joined · <b>{crowd.active}</b> active
			<span class="bf">· {crowd.backfill_on} backfill bots</span>
		</span>
	</header>
	{#if crowd.top.length}
		<ol>
			{#each crowd.top as p (p.name)}
				<li class={{ me: p.name === myName, first: p.rank === 1 && over }}>
					<span class="rk num">{p.rank}</span>
					<span class="nm" title={p.name}>{p.name}</span>
					<span class="star" title={p.tipped ? `tipped ${p.tipped}×` : ''}>{p.tipped ? '★'.repeat(Math.min(3, p.tipped)) : ''}</span>
					<span class="tr num">{p.trades}<small>tr</small></span>
					<span class={['x', 'num', p.extracted >= 0 ? 'pos' : 'neg']}>{signedCredits(p.extracted)}</span>
				</li>
			{/each}
		</ol>
	{:else}
		<p class="empty">{crowd.joined ? 'Nobody has traded yet.' : 'Nobody has joined yet.'}</p>
	{/if}
	<p class="foot">★ held a tip before · ranked by what they took from the makers</p>
</section>

<style>
	.crowd {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		gap: 0.3rem;
		padding: 0.5rem 0.65rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		overflow: hidden;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.5rem;
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.counts {
		font-size: 0.72rem;
		color: var(--text-3);
		white-space: nowrap;
	}
	.counts b {
		color: var(--text);
	}
	.bf {
		color: var(--text-3);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: start;
		gap: 2px;
		min-height: 0;
		overflow: hidden;
	}
	li {
		display: grid;
		grid-template-columns: 1.5rem minmax(0, 1fr) 2.4rem 2.4rem 5rem;
		align-items: center;
		gap: 0.35rem;
		padding: 0.12rem 0.3rem;
		border-radius: 4px;
		font-size: 0.88rem;
	}
	li:nth-child(odd) {
		background: color-mix(in srgb, var(--text-3) 6%, transparent);
	}
	li.me {
		outline: 1.5px solid var(--text-2);
	}
	li.first {
		background: color-mix(in srgb, var(--gold) 18%, transparent);
	}
	.rk {
		font-weight: 800;
		color: var(--text-3);
		text-align: right;
	}
	.nm {
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.star {
		color: var(--tip);
		font-size: 0.72rem;
		letter-spacing: -0.05em;
		white-space: nowrap;
	}
	.tr {
		text-align: right;
		font-size: 0.75rem;
		color: var(--text-3);
	}
	.tr small {
		margin-left: 1px;
		font-size: 0.6rem;
	}
	.x {
		text-align: right;
		font-weight: 800;
	}
	.pos {
		color: var(--up);
	}
	.neg {
		color: var(--down);
	}
	.empty,
	.foot {
		margin: 0;
		font-size: 0.7rem;
		color: var(--text-3);
	}
</style>
