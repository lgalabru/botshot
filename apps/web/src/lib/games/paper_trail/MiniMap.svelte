<script lang="ts">
	// One reader's own map in small: the same shading as the room, a cell over the line in red,
	// and after a flip the true cell outlined in gold.
	import type { Heat } from './types.ts';

	let {
		heat,
		prior,
		line,
		truths = [],
		broken = [],
		cell = 10,
		label
	}: {
		heat: Heat;
		prior: [number, number];
		line: number;
		/** Per company, the outcome index shown true (a flip or a broken story), or -1. */
		truths?: number[];
		/** Per company, whether its story broke: the row is dimmed. */
		broken?: boolean[];
		cell?: number;
		label: string;
	} = $props();

	const shade = (p: number, o: number) => {
		const base = o === 0 ? prior[0] : prior[1];
		return Math.max(0, Math.min(1, (p - base) / Math.max(1e-9, line - base)));
	};
</script>

<div class="mini" role="img" aria-label={label} style:--s="{cell}px">
	{#each heat as row, c (c)}
		{#each row as p, o (o)}
			<i
				class={{ none: o === 0, over: o > 0 && p >= line && !broken[c], truth: truths[c] === o, dim: broken[c] }}
				style:--h={o === 0 ? p : shade(p, o)}
			></i>
		{/each}
	{/each}
</div>

<style>
	.mini {
		display: grid;
		grid-template-columns: repeat(7, var(--s));
		grid-auto-rows: var(--s);
		gap: 2px;
		flex: none;
	}
	i {
		border-radius: 2px;
		background: color-mix(in srgb, var(--pt-heat) calc(var(--h) * 80%), var(--pt-cold));
	}
	i.none {
		background: color-mix(in srgb, #8b95a8 calc(var(--h) * 30%), var(--pt-cold));
	}
	i.over {
		background: var(--pt-red);
		box-shadow: 0 0 4px var(--pt-red);
	}
	i.dim {
		opacity: 0.35;
	}
	i.truth {
		outline: 2px solid var(--gold);
		outline-offset: -1px;
		opacity: 1;
	}
</style>
