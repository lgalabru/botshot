<script lang="ts">
	// A bag of tokens in the match's kind order: small counts as repeated glyphs ("◆◆◆"), larger
	// ones as a glyph and a count, so a bag never runs wider than its box.
	import Token from './Token.svelte';
	import type { Bag, KindInfo } from './types.ts';
	import { bagEntries, kindColor, kindOrder } from './view.ts';

	let {
		bag,
		kinds,
		size = 13,
		repeatUpTo = 3,
		hollow = false,
		empty = '—'
	}: { bag: Bag; kinds: KindInfo[]; size?: number; repeatUpTo?: number; hollow?: boolean; empty?: string } = $props();

	const entries = $derived(bagEntries(bag, kindOrder(kinds)));
</script>

<span class="bag">
	{#each entries as [kind, n] (kind)}
		<span class="grp" title="{n} {kind}">
			{#if n <= repeatUpTo}
				{#each Array.from({ length: n }, (_, i) => i) as i (i)}<Token {kind} color={kindColor(kinds, kind)} {size} {hollow} />{/each}
			{:else}
				<Token {kind} color={kindColor(kinds, kind)} {size} {hollow} /><b class="n num">{n}</b>
			{/if}
		</span>
	{:else}
		<span class="none">{empty}</span>
	{/each}
</span>

<style>
	.bag {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.1rem 0.4rem;
		min-width: 0;
	}
	.grp {
		display: inline-flex;
		align-items: center;
		gap: 1px;
		white-space: nowrap;
	}
	.n {
		margin-left: 0.12rem;
		font-size: 0.85em;
		font-weight: 800;
	}
	.none {
		color: var(--text-3);
	}
</style>
