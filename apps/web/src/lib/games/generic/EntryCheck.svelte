<script lang="ts">
	// A module entry's check, in words and a shape: the stage does not lock until it passes.
	import type { EntryCheck } from '../../api/types.ts';
	import Icon from '../../components/Icon.svelte';

	let { check }: { check: EntryCheck } = $props();
</script>

<span class="check" role="status">
	{#if check.status === 'passed'}<span class="tag good"><Icon name="check" size={12} /> check passed</span>
	{:else if check.status === 'failed'}<span class="tag bad"><Icon name="x" size={12} /> check failed</span>
	{:else}<span class="tag warn"><span class="spin" aria-hidden="true"></span> checking</span>{/if}
	{#if check.detail}<span class="tiny muted">{check.detail}</span>{/if}
</span>

<style>
	.check {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
	}
	.spin {
		width: 0.6rem;
		height: 0.6rem;
		border-radius: 50%;
		border: 2px solid currentColor;
		border-right-color: transparent;
		animation: spin 0.8s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
</style>
