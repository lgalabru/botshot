<script lang="ts">
	// The tape the readers read: time into the round, trader code, side, size, company and price,
	// newest first. The codes the room has reason to watch, those trading the suspected cells'
	// way, are picked out.
	import type { TapeLine } from './view.ts';

	let { lines, watched, over }: { lines: TapeLine[]; watched: string[]; over: boolean } = $props();
</script>

<section class="tape" aria-label="The tape">
	<header>
		<h3>The tape</h3>
		{#if watched.length}
			<span class="watch">watching {#each watched as w (w)}<b class="num">{w}</b>{/each}</span>
		{:else}
			<span class="hint">{over ? 'closed' : 'every order and fill'}</span>
		{/if}
	</header>
	<ol>
		{#each lines as l (l.id)}
			<li class={[l.kind, l.side, { watched: l.watched }]}>
				<span class="t num">{l.time}</span>
				<span class="who num">{l.trader}</span>
				<span class="sd">{l.side === 'buy' ? 'B' : 'S'}</span>
				<span class="sz num">{l.size}</span>
				<span class="tk">{l.ticker}</span>
				<span class="px num">{l.price}</span>
				<span class="nt">{l.note}</span>
			</li>
		{:else}
			<li class="empty">Nothing traded yet.</li>
		{/each}
	</ol>
</section>

<style>
	.tape {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.4rem;
		padding: 0.6rem 0.7rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
		overflow: hidden;
		container: tape / inline-size;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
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
	.hint {
		font-size: 0.72rem;
		color: var(--text-3);
	}
	.watch {
		display: flex;
		gap: 0.3rem;
		align-items: baseline;
		font-size: 0.68rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
	}
	.watch b {
		padding: 0 0.3rem;
		border-radius: 0.25rem;
		background: color-mix(in srgb, var(--pt-amber) 25%, transparent);
		color: var(--pt-amber);
		font-size: 0.74rem;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: start;
		gap: 1px;
		overflow: hidden;
		min-height: 0;
		mask-image: linear-gradient(180deg, #000 85%, transparent);
	}
	li {
		display: grid;
		grid-template-columns: 2.3rem 3.3rem 1rem 1.7rem 2.6rem minmax(0, 1fr) 4.2rem;
		gap: 0.3rem;
		align-items: baseline;
		padding: 0.14rem 0.3rem;
		border-radius: 0.25rem;
		font-size: 0.78rem;
		white-space: nowrap;
	}
	/* A phone: the note column goes so the price keeps its room. */
	@container tape (max-width: 20.4rem) {
		li {
			grid-template-columns: 2.3rem 3.3rem 1rem 1.7rem 2.6rem minmax(0, 1fr);
		}
		.nt {
			display: none;
		}
	}
	li.fill {
		background: color-mix(in srgb, var(--surface-2) 60%, transparent);
	}
	li.watched {
		background: color-mix(in srgb, var(--pt-amber) 16%, transparent);
		box-shadow: inset 3px 0 0 var(--pt-amber);
	}
	li.watched .who {
		color: var(--pt-amber);
		font-weight: 900;
	}
	.t {
		color: var(--text-3);
	}
	.who {
		font-weight: 700;
		color: var(--text-2);
	}
	.sd {
		font-weight: 900;
	}
	.buy .sd {
		color: var(--up);
	}
	.sell .sd {
		color: var(--down);
	}
	.sz {
		text-align: right;
		font-weight: 700;
	}
	.tk {
		font-weight: 800;
	}
	.px {
		text-align: right;
	}
	.nt {
		font-size: 0.66rem;
		color: var(--text-3);
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.empty {
		display: block;
		color: var(--text-3);
	}
</style>
