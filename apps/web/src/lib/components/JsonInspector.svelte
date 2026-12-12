<script lang="ts">
	// A collapsible view of any JSON value: objects and arrays fold, primitives are coloured by
	// type. The generic fallback for parts of a game's document no component draws yet.
	import JsonInspector from './JsonInspector.svelte';

	let {
		value,
		name = null,
		open = false,
		depth = 0
	}: { value: unknown; name?: string | null; open?: boolean; depth?: number } = $props();

	const isArray = $derived(Array.isArray(value));
	const isObject = $derived(value != null && typeof value === 'object');
	const entries = $derived(isObject ? (isArray ? (value as unknown[]).map((v, i) => [String(i), v] as const) : Object.entries(value as object)) : []);
	const preview = $derived(isArray ? `[${(value as unknown[]).length}]` : `{${entries.length}}`);
	const kind = (v: unknown) => (v === null ? 'null' : typeof v);
</script>

{#if isObject}
	<details class="node" open={open || depth === 0}>
		<summary>{#if name != null}<span class="key">{name}</span>: {/if}<span class="meta">{preview}</span></summary>
		<div class="children">
			{#each entries.slice(0, 200) as [k, v] (k)}
				<JsonInspector value={v} name={k} depth={depth + 1} />
			{/each}
			{#if entries.length > 200}<div class="meta">… {entries.length - 200} more</div>{/if}
		</div>
	</details>
{:else}
	<div class="leaf">{#if name != null}<span class="key">{name}</span>: {/if}<span class={['v', kind(value)]}>{typeof value === 'string' ? JSON.stringify(value) : String(value)}</span></div>
{/if}

<style>
	.node,
	.leaf {
		font-family: var(--mono);
		font-size: 0.8rem;
		line-height: 1.55;
	}
	summary {
		cursor: pointer;
		list-style-position: inside;
	}
	.children {
		padding-left: 1rem;
		border-left: 1px solid var(--border);
		margin-left: 0.25rem;
	}
	.leaf {
		padding-left: 0.9rem;
		overflow-wrap: anywhere;
	}
	.key {
		color: var(--text-2);
	}
	.meta {
		color: var(--text-3);
	}
	.string {
		color: var(--good);
	}
	.number {
		color: var(--info);
	}
	.boolean {
		color: var(--warn);
	}
	.null {
		color: var(--text-3);
	}
</style>
