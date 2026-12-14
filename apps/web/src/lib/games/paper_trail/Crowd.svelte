<script lang="ts">
	// The crowd: how many people and simulated traders, how busy the tape is, and the top traders
	// by profit.
	import Sparkline from '../../show/Sparkline.svelte';
	import type { Crowd } from './types.ts';
	import { credits, signedWhole } from './view.ts';

	let { crowd, flow, myName = null, max = 5 }: { crowd: Crowd; flow: number[]; myName?: string | null; max?: number } = $props();
</script>

<section class="crowd" aria-label="The crowd">
	<header>
		<h3>Top traders</h3>
		<span class="counts num"><b>{crowd.real}</b> people · <b>{crowd.backfill}</b> simulated</span>
	</header>
	<ol>
		{#each crowd.people.slice(0, max) as p (p.rank)}
			<li class={{ me: p.name === myName }}>
				<span class="r num">{p.rank}</span>
				<span class="n">{p.name}</span>
				<span class={['v', 'num', p.profit > 0 ? 'up' : p.profit < 0 ? 'down' : '']}>{signedWhole(p.profit)}</span>
			</li>
		{:else}
			<li class="empty">Nobody in the crowd yet.</li>
		{/each}
	</ol>
	<footer>
		<span class="num">{crowd.real_active} trading now · pot {credits(crowd.pot, 0)}</span>
		<Sparkline values={flow} width={110} height={22} color="var(--pt-ink)" label="Orders and fills per tick" />
	</footer>
</section>

<style>
	.crowd {
		display: grid;
		align-content: start;
		gap: 0.35rem;
		padding: 0.6rem 0.7rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	header,
	footer {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 0.5rem;
		min-width: 0;
	}
	h3 {
		margin: 0;
		font-size: 0.8rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	.counts,
	footer {
		font-size: 0.72rem;
		color: var(--text-3);
		white-space: nowrap;
	}
	.counts b {
		color: var(--text);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 2px;
	}
	li {
		display: grid;
		grid-template-columns: 1.3rem minmax(0, 1fr) auto;
		gap: 0.4rem;
		padding: 0.15rem 0.35rem;
		border-radius: 0.25rem;
		font-size: 0.84rem;
		background: color-mix(in srgb, var(--surface-2) 70%, transparent);
	}
	li:first-child {
		background: color-mix(in srgb, var(--gold) 14%, var(--surface-2));
	}
	li.me {
		outline: 1px solid var(--accent);
	}
	.r {
		color: var(--text-3);
		font-weight: 800;
	}
	.n {
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.v {
		font-weight: 800;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.empty {
		display: block;
		color: var(--text-3);
		background: none;
	}
</style>
