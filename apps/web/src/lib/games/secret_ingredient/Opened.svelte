<script lang="ts">
	// The opening at the end: what the ingredient was, structure by structure with the feeds named
	// from the card, the twist and its step, whether the seal held, and what the crowd's pool paid.
	import type { Card, Opened } from './types.ts';
	import { structureWords, TWIST_WORDS } from './view.ts';

	let { opened, card, payout }: { opened: Opened; card: Card | null; payout: string | null } = $props();
</script>

<section class="opened" aria-label="The ingredient, opened">
	<h3>The secret ingredient</h3>
	<ol>
		{#each opened.kinds as k, i (i)}<li>{structureWords(k, card)}.</li>{/each}
	</ol>
	{#if opened.twist}
		<p class="twist"><b>Twist at step {opened.twist.step.toLocaleString('en-US')}:</b> {TWIST_WORDS[opened.twist.kind]}.</p>
	{:else}
		<p class="twist muted">No twist: the market held all service.</p>
	{/if}
	{#if payout}<p class="paid">{payout}</p>{/if}
</section>

<style>
	.opened {
		display: grid;
		align-content: start;
		gap: 0.35rem;
		padding: 0.6rem 0.75rem;
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--gold) 9%, var(--stage-panel));
		border: 1px solid color-mix(in srgb, var(--gold) 45%, var(--stage-line));
		min-width: 0;
		min-height: 0;
		overflow: hidden;
		animation: rise 0.6s ease-out both;
	}
	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(10px);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.opened {
			animation: none;
		}
	}
	h3 {
		margin: 0;
		font-size: 0.78rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--gold);
	}
	ol {
		margin: 0;
		padding-left: 1.2rem;
		display: grid;
		gap: 0.15rem;
		font-size: 0.95rem;
		font-weight: 650;
	}
	p {
		margin: 0;
		font-size: 0.9rem;
	}
	.twist b {
		color: var(--gold);
	}
	.paid {
		color: var(--text-2);
		font-size: 0.82rem;
	}
</style>
