<script lang="ts">
	import type { Snippet } from 'svelte';

	let { title, children }: { title: string; children?: Snippet } = $props();
</script>

<div class="empty">
	<strong>{title}</strong>
	{#if children}<div class="muted small">{@render children()}</div>{/if}
</div>

<style>
	.empty {
		border: 1px dashed var(--border-strong);
		border-radius: var(--radius);
		padding: 1.25rem;
		text-align: center;
		display: grid;
		gap: 0.3rem;
		color: var(--text-2);
	}
	.empty strong {
		color: var(--text);
	}
</style>
