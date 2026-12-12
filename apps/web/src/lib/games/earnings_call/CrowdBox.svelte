<script lang="ts">
	// The crowd on the stage: how many are in, which way they lean on the token, and the top
	// traders by what they have made over the match.
	import type { EcPublic } from './types.ts';
	import { crowdLean } from './view.ts';

	let { crowd, limit, myId = null, maxNet }: { crowd: EcPublic['crowd']; limit: number; myId?: string | null; maxNet: number } = $props();

	const lean = $derived(crowdLean(crowd.position));
	const share = $derived(maxNet > 0 ? Math.min(1, Math.abs(crowd.position) / maxNet) : 0);
</script>

<section class="crowd" aria-label="The crowd">
	<header>
		<h3>Crowd</h3>
		<span class="n num">{crowd.count} in</span>
		<span class={['lean', lean.side]}>{lean.words}</span>
	</header>
	<div class="bar" aria-hidden="true">
		<i class="mid"></i>
		<i class={['fill', lean.side]} style:width="{share * 50}%"></i>
	</div>
	<ol>
		{#each crowd.board.slice(0, limit) as r, i (r.spectator_id)}
			<li class={{ me: r.spectator_id === myId }}>
				<span class="rk num">{i + 1}</span>
				<span class="nm">{r.name}</span>
				<span class={['v', 'num', r.value > 0.5 ? 'up' : r.value < -0.5 ? 'down' : '']}>{r.label}</span>
			</li>
		{:else}
			<li class="none">Nobody in the crowd yet.</li>
		{/each}
	</ol>
</section>

<style>
	.crowd {
		display: grid;
		grid-template-rows: auto auto minmax(0, 1fr);
		gap: 0.35rem;
		min-height: 0;
		min-width: 0;
		padding: 0.5rem 0.6rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	header {
		display: flex;
		align-items: baseline;
		gap: 0.6rem;
		white-space: nowrap;
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.n {
		font-size: 0.78rem;
		color: var(--text-3);
	}
	.lean {
		margin-left: auto;
		font-size: 0.82rem;
		font-weight: 850;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--text-3);
	}
	.lean.long {
		color: var(--up);
	}
	.lean.short {
		color: var(--down);
	}
	.bar {
		position: relative;
		height: 6px;
		border-radius: 3px;
		background: color-mix(in srgb, var(--text) 9%, transparent);
	}
	.bar .mid {
		position: absolute;
		left: 50%;
		top: -2px;
		bottom: -2px;
		width: 1px;
		background: var(--text-3);
	}
	.bar .fill {
		position: absolute;
		top: 0;
		bottom: 0;
		border-radius: 3px;
		transition: width 0.4s;
	}
	.fill.long {
		left: 50%;
		background: var(--up);
	}
	.fill.short {
		right: 50%;
		background: var(--down);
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
		grid-template-columns: 1rem minmax(0, 1fr) auto;
		gap: 0.4rem;
		font-size: 0.8rem;
		padding: 0.08rem 0.2rem;
		border-radius: 4px;
	}
	li.me {
		background: color-mix(in srgb, var(--accent) 16%, transparent);
	}
	li.none {
		display: block;
		color: var(--text-3);
	}
	.rk {
		color: var(--text-3);
		text-align: right;
		font-weight: 800;
	}
	.nm {
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.v {
		font-weight: 800;
		color: var(--text-3);
	}
	.v.up {
		color: var(--up);
	}
	.v.down {
		color: var(--down);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	@media (prefers-reduced-motion: reduce) {
		.bar .fill {
			transition: none;
		}
	}
</style>
