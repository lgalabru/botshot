<script lang="ts">
	// The card, small, beside training: the ten feeds by name, the structures and the twist, the
	// cap, and the seal. The reveal shows it full screen; this keeps it in view while teams cook.
	import type { SiPublic, SiSettings } from './types.ts';
	import { feedNames, kib, short } from './view.ts';

	let { pub, settings }: { pub: SiPublic; settings: SiSettings } = $props();

	const feeds = $derived(feedNames(pub.card));
	const n = $derived(pub.card?.structures ?? settings.structures);
	const twist = $derived(pub.card?.twist ?? settings.twist);
</script>

<section class="card" aria-label="The card">
	<header>
		<h3>The card</h3>
		<span class="facts num">{n} {n === 1 ? 'structure' : 'structures'} · {twist ? 'twist' : 'no twist'} · cap {kib(settings.max_model_bytes)}</span>
	</header>
	<ol>
		{#each feeds as f (f.id)}
			<li><b>{f.id}</b><span title={f.name}>{f.name}</span></li>
		{/each}
	</ol>
	{#if pub.card?.commit}<p class="seal num" title={pub.card.commit}>sealed {short(pub.card.commit, 16)}…</p>{/if}
</section>

<style>
	.card {
		display: grid;
		align-content: start;
		gap: 0.35rem;
		margin: 0;
		padding: 0.55rem 0.65rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
		min-height: 0;
		overflow: hidden;
	}
	header {
		display: grid;
	}
	h3 {
		margin: 0;
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
	}
	.facts {
		font-size: 0.72rem;
		color: var(--text-3);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.18rem 0.6rem;
	}
	li {
		display: flex;
		gap: 0.4rem;
		align-items: baseline;
		min-width: 0;
		font-size: 0.8rem;
	}
	li b {
		color: var(--si-kitchen);
		font-weight: 900;
	}
	li span {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		color: var(--text-2);
	}
	.seal {
		margin: 0;
		font-size: 0.7rem;
		color: var(--text-3);
		font-family: var(--mono, monospace);
	}
</style>
