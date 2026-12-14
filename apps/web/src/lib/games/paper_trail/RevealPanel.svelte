<script lang="ts">
	// The reveal, a company at a time: what really happened, the jump, the price going from its
	// last fair value to the close, and the insider behind it with what it made or forfeited.
	import type { Phase, RevealView } from './types.ts';
	import { credits, jumpText, price, signedWhole, type RevealLine } from './view.ts';

	let { lines, reveal, phase, flipped }: { lines: RevealLine[]; reveal: RevealView; phase: Phase; flipped: number } = $props();

	const pot = $derived(reveal.pot_paid);
	const busted = $derived(reveal.insiders.filter((i) => i.busted));
	const forfeited = $derived(reveal.insiders.reduce((s, i) => s + i.forfeit, 0));
</script>

<section class="reveal" aria-label="The reveal">
	<header>
		<span class="eyebrow">{phase === 'reveal' ? 'The reveal' : 'Round over'}</span>
		<h3>Round {reveal.round}: what really happened</h3>
		<span class="count num">{Math.min(flipped, lines.length)}/{lines.length}</span>
	</header>
	<ol>
		{#each lines as l (l.company)}
			<li class={{ flipped: l.flipped, news: l.outcome !== 'none', bust: l.insider?.busted }}>
				<span class="tk">{l.ticker}</span>
				{#if l.flipped}
					<span class="what">
						<b>{l.outcome === 'none' ? 'No news' : l.label}</b>
						{#if l.outcome !== 'none'}<i class={['num', l.jumpPct < 0 ? 'down' : 'up']}>{jumpText(l.jumpPct)}{#if l.broke}<small> · broke early</small>{/if}</i>{/if}
					</span>
					<span class="move num">{price(l.fairEnd)} <span class="arrow">→</span> <b>{price(l.close)}</b></span>
					<span class="who">
						{#if l.insider}
							<b class="num">{l.insider.trader}</b>
							<small>{l.insider.kind === 'person' ? 'a person' : 'simulated'}{l.insider.by === 'auto' ? ', chosen for them' : ''}</small>
							{#if l.insider.busted}
								<span class="tag bad">Busted · forfeits {credits(l.insider.forfeit, 0)}</span>
							{:else}
								<span class={['tag', l.insider.profit >= 0 ? 'good' : 'bad']}>Got away · {signedWhole(l.insider.profit)}</span>
							{/if}
						{:else}
							<small class="muted">no insider</small>
						{/if}
					</span>
				{:else}
					<span class="back">Sealed</span>
				{/if}
			</li>
		{/each}
	</ol>
	<footer class="num">
		{#if flipped >= lines.length}
			{#if forfeited > 0}
				<span class="pot">Pot: {credits(forfeited)} forfeited by {busted.length} busted insider{busted.length === 1 ? '' : 's'}{pot.to ? ` · ${credits(pot.each)} to each of ${pot.to} traders` : ''}</span>
			{:else}
				<span class="muted">Nobody forfeited this round: the pot is not paid.</span>
			{/if}
		{:else}
			<span class="muted">The readers' scores land when every company has turned over.</span>
		{/if}
	</footer>
</section>

<style>
	.reveal {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		gap: 0.5rem;
		padding: 0.7rem 0.8rem;
		border-radius: var(--radius);
		background: linear-gradient(180deg, color-mix(in srgb, var(--gold) 10%, var(--stage-panel)), var(--stage-panel) 40%);
		border: 1px solid color-mix(in srgb, var(--gold) 50%, var(--stage-line));
		min-height: 0;
		min-width: 0;
	}
	header {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: baseline;
	}
	.eyebrow {
		grid-column: 1 / -1;
		font-size: 0.66rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--gold);
	}
	h3 {
		margin: 0;
		font-family: var(--display);
		font-size: 1.4rem;
		font-weight: 900;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.count {
		font-weight: 800;
		color: var(--text-3);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-rows: repeat(6, minmax(0, 1fr));
		gap: 0.35rem;
		min-height: 0;
	}
	li {
		display: grid;
		grid-template-columns: 3.6rem minmax(0, 1fr) auto minmax(0, 1.25fr);
		gap: 0.6rem;
		align-items: center;
		padding: 0.3rem 0.6rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
	}
	li.flipped {
		animation: turn 0.55s cubic-bezier(0.2, 0.9, 0.3, 1.2) both;
	}
	li.flipped.news {
		border-color: var(--gold);
		background: color-mix(in srgb, var(--gold) 10%, var(--surface-2));
	}
	li.flipped.bust {
		border-color: var(--pt-red);
		background: color-mix(in srgb, var(--pt-red) 12%, var(--surface-2));
	}
	.tk {
		font-family: var(--display);
		font-size: 1.15rem;
		font-weight: 900;
	}
	.what {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0 0.45rem;
		min-width: 0;
	}
	.what b {
		font-size: 0.98rem;
		white-space: nowrap;
	}
	.what i {
		font-style: normal;
		font-weight: 900;
		white-space: nowrap;
	}
	.what small {
		font-size: 0.7rem;
		font-weight: 700;
		color: #ffb4b0;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.move {
		font-size: 0.86rem;
		color: var(--text-2);
		white-space: nowrap;
	}
	.move b {
		color: var(--text);
		font-size: 1rem;
	}
	.arrow {
		color: var(--text-3);
	}
	.who {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.1rem 0.4rem;
		min-width: 0;
	}
	.who b {
		font-weight: 900;
		color: var(--pt-amber);
	}
	.who small {
		font-size: 0.68rem;
		color: var(--text-3);
	}
	.tag {
		padding: 0 0.35rem;
		border-radius: 0.25rem;
		font-size: 0.7rem;
		font-weight: 900;
		white-space: nowrap;
	}
	.tag.good {
		background: color-mix(in srgb, var(--up) 22%, transparent);
		color: var(--up);
	}
	.tag.bad {
		background: color-mix(in srgb, var(--pt-red) 25%, transparent);
		color: #ffb4b0;
	}
	.back {
		grid-column: 2 / -1;
		height: 100%;
		display: grid;
		place-items: center start;
		padding-left: 0.6rem;
		border-radius: 0.3rem;
		background: repeating-linear-gradient(135deg, var(--surface-3) 0 7px, var(--surface-2) 7px 14px);
		font-size: 0.72rem;
		font-weight: 900;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.muted {
		color: var(--text-3);
	}
	footer {
		font-size: 0.84rem;
		min-height: 1.2em;
	}
	.pot {
		color: var(--gold);
		font-weight: 800;
	}
	@keyframes turn {
		from {
			transform: rotateX(80deg);
			opacity: 0.2;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		li.flipped {
			animation: none;
		}
	}
</style>
