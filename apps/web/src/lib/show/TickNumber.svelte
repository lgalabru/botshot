<script lang="ts">
	// A number that rolls to its new value instead of jumping, so a change reads as motion.
	// With reduced motion it simply changes.
	import { cubicOut } from 'svelte/easing';
	import { prefersReducedMotion, Tween } from 'svelte/motion';
	import { compact } from './format.ts';

	let {
		value,
		format = compact,
		duration = 600
	}: { value: number; format?: (n: number) => string; duration?: number } = $props();

	// svelte-ignore state_referenced_locally
	const tween = new Tween(value, { duration, easing: cubicOut });
	$effect(() => {
		tween.set(value, { duration: prefersReducedMotion.current ? 0 : duration });
	});
</script>

<span class="tick">{format(tween.current)}</span>

<style>
	.tick {
		font-variant-numeric: tabular-nums;
	}
</style>
