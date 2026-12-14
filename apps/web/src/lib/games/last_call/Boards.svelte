<script lang="ts">
	// The crowd's top ten, and one board that ranks agents and people together by stack: the
	// whole field in one pool. The viewer's own row is marked when it is shown.
	import type { CrowdRow, FieldRow, LcPublic, SpectatorMine } from './types.ts';
	import { chips, shortChips } from './view.ts';

	let {
		crowd,
		field,
		counts,
		me = null
	}: {
		crowd: CrowdRow[];
		field: FieldRow[];
		counts: LcPublic['counts'];
		me?: SpectatorMine | null;
	} = $props();

	const mine = $derived(me ? `spec:${me.spectator_id}` : null);
</script>

<section class="boards" aria-label="Boards">
	<div class="col">
		<h3>Crowd <span class="sub num">{chips(counts.humans_in)} of {chips(counts.humans_seated)} in</span></h3>
		<ol>
			{#each crowd as r (r.spectator_id || r.name)}
				<li class={{ out: r.status === 'out', me: me?.spectator_id === r.spectator_id }}>
					<span class="rk num">{r.rank}</span>
					<span class="nm">{r.name}</span>
					<span class="v num">{r.status === 'out' ? 'out' : shortChips(r.stack)}</span>
				</li>
			{:else}
				<li class="none">Nobody from the crowd has sat down yet.</li>
			{/each}
		</ol>
	</div>
	<div class="col">
		<h3>Whole field <span class="sub">agents and people</span></h3>
		<ol>
			{#each field as r, i (r.pid)}
				<li class={[r.kind, { me: r.pid === mine }]}>
					<span class="rk num">{i + 1}</span>
					<span class="nm">{r.name}</span>
					<span class="kind">{r.kind === 'agent' ? 'AI' : ''}</span>
					<span class="v num">{shortChips(r.stack)}</span>
				</li>
			{/each}
		</ol>
	</div>
</section>

<style>
	.boards {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.7rem;
		padding: 0.55rem 0.65rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
		overflow: hidden;
	}
	.col {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.3rem;
		min-width: 0;
		min-height: 0;
	}
	h3 {
		margin: 0;
		display: flex;
		flex-direction: column;
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	.sub {
		font-size: 0.66rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
	}
	/* Rows that do not fit wrap into a second column, hidden: never half a row. */
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		flex-wrap: wrap;
		align-content: flex-start;
		column-gap: 2rem;
		row-gap: 0.1rem;
		min-height: 0;
		overflow: hidden;
	}
	li {
		width: 100%;
		display: grid;
		grid-template-columns: 1.3rem minmax(0, 1fr) auto auto;
		align-items: baseline;
		gap: 0.3rem;
		padding: 0.12rem 0.3rem;
		border-radius: 5px;
		font-size: 0.82rem;
	}
	li:nth-child(odd) {
		background: color-mix(in srgb, var(--text) 3%, transparent);
	}
	li.me {
		background: color-mix(in srgb, #f0b44c 22%, transparent);
		box-shadow: inset 0 0 0 1px #f0b44c;
	}
	li.out {
		opacity: 0.5;
	}
	.rk {
		font-size: 0.72rem;
		color: var(--text-3);
		text-align: right;
	}
	.nm {
		font-weight: 650;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.kind {
		font-size: 0.58rem;
		font-weight: 900;
		letter-spacing: 0.06em;
		color: #f0b44c;
	}
	.agent .nm {
		color: #f6d28e;
	}
	.v {
		font-weight: 800;
		text-align: right;
		min-width: 2.6rem;
	}
	.none {
		display: block;
		color: var(--text-3);
		font-size: 0.8rem;
	}
	@container lc (max-width: 760px) {
		.boards {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
