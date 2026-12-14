<script lang="ts">
	// A game's house text: the fixed words it wraps around every entry, which every seat's model
	// reads before the entry. Shown wherever an entry is written or read, folded by default so it
	// does not push the entry box away. Plain text.
	let {
		text,
		open = false,
		title = 'The house text: every model reads this first, then the entry'
	}: { text: string; open?: boolean; title?: string } = $props();
</script>

<details class="house" {open}>
	<summary>{title}</summary>
	<pre>{text}</pre>
</details>

<style>
	.house {
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		min-width: 0;
	}
	summary {
		cursor: pointer;
		padding: 0.45rem 0.7rem;
		font-size: 0.85rem;
		font-weight: 650;
		color: var(--text-2);
	}
	summary:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	pre {
		margin: 0;
		padding: 0.2rem 0.8rem 0.7rem;
		max-height: 22rem;
		overflow: auto;
		font-family: var(--font);
		font-size: 0.85rem;
		line-height: 1.45;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		color: var(--text-2);
	}
</style>
