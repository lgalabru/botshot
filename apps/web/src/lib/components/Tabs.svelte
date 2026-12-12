<script lang="ts" module>
	export interface TabItem {
		id: string;
		label: string;
		/** A short marker after the label: a count, or "live". */
		badge?: string | null;
		live?: boolean;
	}
</script>

<script lang="ts">
	// Tabs with the keyboard behaviour screen-reader users expect: arrows move between tabs.
	import type { Snippet } from 'svelte';

	let {
		tabs,
		selected,
		onselect,
		label,
		children
	}: { tabs: TabItem[]; selected: string; onselect: (id: string) => void; label: string; children: Snippet } = $props();

	const uid = $props.id();

	function key(event: KeyboardEvent) {
		const i = tabs.findIndex((t) => t.id === selected);
		let next: number | null = null;
		if (event.key === 'ArrowRight') next = (i + 1) % tabs.length;
		else if (event.key === 'ArrowLeft') next = (i + tabs.length - 1) % tabs.length;
		else if (event.key === 'Home') next = 0;
		else if (event.key === 'End') next = tabs.length - 1;
		if (next == null) return;
		event.preventDefault();
		onselect(tabs[next].id);
		document.getElementById(`${uid}-tab-${tabs[next].id}`)?.focus();
	}
</script>

<div class="tabs" role="tablist" aria-label={label}>
	{#each tabs as t (t.id)}
		<button
			role="tab"
			type="button"
			id="{uid}-tab-{t.id}"
			aria-selected={selected === t.id}
			aria-controls="{uid}-panel"
			tabindex={selected === t.id ? 0 : -1}
			onclick={() => onselect(t.id)}
			onkeydown={key}
		>
			{t.label}
			{#if t.live}<span class="live-dot"></span><span class="visually-hidden">(live)</span>{/if}
			{#if t.badge}<span class="count">{t.badge}</span>{/if}
		</button>
	{/each}
</div>
<div class="panel" role="tabpanel" id="{uid}-panel" aria-labelledby="{uid}-tab-{selected}">
	{@render children()}
</div>

<style>
	.tabs {
		display: flex;
		gap: 0.25rem;
		margin: 1.25rem 0 1rem;
		border-bottom: 1px solid var(--border);
		overflow-x: auto;
	}
	.tabs button {
		border: none;
		background: transparent;
		border-radius: 0;
		border-bottom: 2px solid transparent;
		color: var(--text-2);
		padding: 0.5rem 0.9rem;
		min-height: 2.5rem;
	}
	.tabs button:hover {
		background: var(--surface-2);
		color: var(--text);
	}
	.tabs button[aria-selected='true'] {
		color: var(--text);
		border-bottom-color: var(--accent);
	}
	.live-dot {
		width: 0.5rem;
		height: 0.5rem;
		border-radius: 50%;
		background: var(--live);
	}
	.count {
		font-size: 0.72rem;
		background: var(--surface-3);
		border-radius: 999px;
		padding: 0 0.4rem;
	}
</style>
