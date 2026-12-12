<script lang="ts">
	// One token: its kind's shape in its kind's colour. Filled when held, hollow when missing.
	// The light rim keeps dark kinds (onyx) visible on the dark stage.
	import { kindShape, shapePath } from './view.ts';

	let {
		kind,
		color,
		size = 14,
		hollow = false,
		title = null
	}: { kind: string; color: string; size?: number; hollow?: boolean; title?: string | null } = $props();

	const d = $derived(shapePath(kindShape(kind)));
</script>

<svg class={['tok', { hollow }]} width={size} height={size} viewBox="0 0 20 20" style:--k={color} role={title ? 'img' : undefined} aria-label={title ?? undefined} aria-hidden={title ? undefined : 'true'}>
	{#if title}<title>{title}</title>{/if}
	<path {d} />
</svg>

<style>
	.tok {
		flex: none;
		display: inline-block;
		vertical-align: -0.15em;
		overflow: visible;
	}
	path {
		fill: var(--k);
		stroke: color-mix(in srgb, var(--k) 55%, #fff);
		stroke-width: 1.4;
		stroke-linejoin: round;
	}
	.hollow path {
		fill: color-mix(in srgb, var(--k) 14%, transparent);
		stroke: color-mix(in srgb, var(--k) 70%, #fff);
		stroke-width: 1.7;
	}
</style>
