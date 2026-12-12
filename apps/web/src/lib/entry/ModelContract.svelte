<script lang="ts">
	import type { Catalog } from '../api/types.ts';
	import Icon from '../components/Icon.svelte';

	let { contract }: { contract: Catalog['stop_hunt'] } = $props();
</script>

<div class="stack">
	<details open>
		<summary><strong>Tensor contract</strong> <span class="muted small">layout version {contract.layout_version}</span></summary>
		<div class="table-wrap">
			<table>
				<thead><tr><th>Tensor</th><th>Direction</th><th>Shape</th><th>Type</th></tr></thead>
				<tbody>
					{#each contract.tensors as t (t.name)}
						<tr><td><code>{t.name}</code></td><td>{t.direction}</td><td class="num"><code>[{t.shape.join(', ')}]</code></td><td><code>{t.dtype}</code></td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</details>
	<details>
		<summary><strong>Observation layout</strong></summary>
		<div class="table-wrap">
			<table>
				<thead><tr><th class="r">Index</th><th>Name</th><th>Meaning</th></tr></thead>
				<tbody>
					{#each contract.observation as o (o.index)}
						<tr><td class="r num">{o.index}</td><td><code>{o.name}</code></td><td class="small">{o.meaning}</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</details>
	{#if contract.samples.length}
		<div>
			<strong class="small">Sample files</strong>
			<ul class="samples">
				{#each contract.samples as s (s.name)}
					<li><a href={s.url} download={s.name}><Icon name="download" size={14} /> {s.name}</a> <span class="muted small">{s.description}</span></li>
				{/each}
			</ul>
		</div>
	{/if}
</div>

<style>
	summary {
		cursor: pointer;
		padding: 0.2rem 0;
	}
	.samples {
		margin: 0.3rem 0 0;
		padding-left: 1.1rem;
		display: grid;
		gap: 0.2rem;
	}
</style>
