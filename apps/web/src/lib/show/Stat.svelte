<script lang="ts">
	// A label, a big number that ticks, its change and a sparkline: the unit of a broadcast
	// stats bar.
	import { compact, signed } from './format.ts';
	import Sparkline from './Sparkline.svelte';
	import TickNumber from './TickNumber.svelte';

	let {
		label,
		value,
		format = compact,
		delta = null,
		deltaFormat = null,
		spark = null,
		color = 'var(--accent)',
		size = 'md'
	}: {
		label: string;
		value: number;
		format?: (n: number) => string;
		delta?: number | null;
		deltaFormat?: ((n: number) => string) | null;
		spark?: number[] | null;
		color?: string;
		size?: 'sm' | 'md' | 'lg';
	} = $props();

	const dir = $derived(delta == null || delta === 0 ? 'flat' : delta > 0 ? 'up' : 'down');
</script>

<div class={['stat', size]} style:--c={color}>
	<div class="label">{label}</div>
	<div class="value"><TickNumber {value} {format} /></div>
	<div class="foot">
		{#if delta != null}
			<span class={['delta', dir]}>
				<span aria-hidden="true">{dir === 'up' ? '▲' : dir === 'down' ? '▼' : '■'}</span>
				{signed(delta, deltaFormat ?? format)}
			</span>
		{/if}
		{#if spark && spark.length > 1}<Sparkline values={spark} {color} width={size === 'lg' ? 150 : 96} height={size === 'lg' ? 34 : 24} />{/if}
	</div>
</div>

<style>
	.stat {
		display: grid;
		gap: 0.1rem;
		min-width: 0;
		padding: 0.6rem 0.8rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-top: 3px solid var(--c);
	}
	.label {
		font-size: 0.7rem;
		font-weight: 700;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.value {
		font-family: var(--display);
		font-weight: 800;
		font-size: 1.7rem;
		line-height: 1.1;
		letter-spacing: -0.02em;
		font-variant-numeric: tabular-nums;
	}
	.sm .value {
		font-size: 1.25rem;
	}
	.lg .value {
		font-size: 2.4rem;
	}
	.foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
		min-height: 1.2rem;
	}
	.delta {
		font-size: 0.8rem;
		font-weight: 700;
		font-variant-numeric: tabular-nums;
	}
	.delta span {
		font-size: 0.6rem;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.flat {
		color: var(--text-3);
	}
</style>
