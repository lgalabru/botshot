<script lang="ts">
	import { prefersReducedMotion } from 'svelte/motion';
	import { fly } from 'svelte/transition';
	import { dismiss, onToasts, type Toast } from './toast.ts';

	let toasts = $state<Toast[]>([]);
	$effect(() => onToasts((list) => (toasts = list)));
</script>

<div class="toasts" role="status" aria-live="polite">
	{#each toasts as t (t.id)}
		<div class={['toast', t.tone]} transition:fly={{ y: 16, duration: prefersReducedMotion.current ? 0 : 180 }}>
			<span>{t.text}</span>
			<button class="ghost small" aria-label="Dismiss" onclick={() => dismiss(t.id)}>×</button>
		</div>
	{/each}
</div>

<style>
	.toasts {
		position: fixed;
		right: 1rem;
		bottom: 1rem;
		display: grid;
		gap: 0.5rem;
		z-index: 100;
		max-width: min(26rem, calc(100vw - 2rem));
	}
	.toast {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding: 0.5rem 0.4rem 0.5rem 0.85rem;
		border-radius: var(--radius);
		background: var(--surface);
		border: 1px solid var(--border-strong);
		border-left: 4px solid var(--info);
		box-shadow: var(--shadow);
		font-size: 0.9rem;
	}
	.toast span {
		flex: 1;
	}
	.bad {
		border-left-color: var(--bad);
	}
	.good {
		border-left-color: var(--good);
	}
	button {
		min-height: 1.6rem;
		padding: 0 0.45rem;
		font-size: 1.1rem;
	}
</style>
