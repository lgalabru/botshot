<script lang="ts">
	// A countdown as text, "0:07", that keeps counting between document updates at `rate` (a
	// replay's speed) and stops at zero. Tabular figures, so it never shifts its neighbours.
	import { countdownText } from '../../show/format.ts';

	let { ms, rate = 1, running = true }: { ms: number; rate?: number; running?: boolean } = $props();

	// Only a new value restarts the count: the prop's expression is read again whenever the
	// objects it comes from change, even when the number is the same.
	const value = $derived(ms);
	let left = $state(0);
	$effect(() => {
		const base = value;
		const start = performance.now();
		left = base;
		if (!running || base <= 0 || rate <= 0) return;
		const id = setInterval(() => {
			left = Math.max(0, base - (performance.now() - start) * rate);
			if (left <= 0) clearInterval(id);
		}, 200);
		return () => clearInterval(id);
	});
</script>

<span class="num">{countdownText(left)}</span>
