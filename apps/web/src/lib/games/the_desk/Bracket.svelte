<script lang="ts">
	// The bracket in full: each table with its desks in finishing order (or as seated), who went
	// through, and the final, with lines from the semi-finals into it.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import type { BracketStage } from './view.ts';
	import { credits, deskColor } from './view.ts';

	let { stages, compact = false, mySeatId = null }: { stages: BracketStage[]; compact?: boolean; mySeatId?: string | null } = $props();

	const semis = $derived(stages.filter((s) => s.index < 2 && stages.length > 1));
	const fin = $derived(stages.at(-1)!);
</script>

{#snippet table(s: BracketStage)}
	<section class={['table', s.state]} aria-label={s.title}>
		<header>
			<span class="title">{s.title}</span>
			<span class="state">{s.state === 'now' ? 'on now' : s.state === 'done' ? 'played' : 'to come'}</span>
		</header>
		<ol>
			{#each s.desks as d, i (d.seat_id ?? `f${i}`)}
				<li class={{ through: d.through, filler: d.filler, open: d.open, champ: s.index === fin.index && s.state === 'done' && i === 0 && d.worth != null, me: d.seat_id != null && d.seat_id === mySeatId }}>
					<span class="pos num">{d.rank ?? '·'}</span>
					{#if d.desk}<span class="letter" style:--c={deskColor(d.desk)}>{d.desk}</span>{:else}<span class="letter blank"></span>{/if}
					{#if d.seat_id}<SeatAvatar seatId={d.seat_id} size={compact ? 16 : 20} />{/if}
					<span class="name" title={d.name}>{d.name}{#if d.filler && d.seat_id == null && !/house/i.test(d.name)}{' '}<small>house</small>{/if}</span>
					{#if d.worth != null}<span class="worth num">{credits(d.worth)}</span>{/if}
					{#if d.through}<span class="go">through</span>{/if}
				</li>
			{/each}
		</ol>
		{#if !compact}<p class="note">{s.note}</p>{/if}
	</section>
{/snippet}

<div class={['bracket', { compact, single: stages.length === 1 }]}>
	{#if semis.length}
		<div class="semis">
			{#each semis as s (s.index)}{@render table(s)}{/each}
		</div>
		<div class="joins" aria-hidden="true"><i></i><i></i></div>
	{/if}
	<div class="final">{@render table(fin)}</div>
</div>

<style>
	.bracket {
		display: grid;
		grid-template-columns: minmax(0, 1.12fr) 2rem minmax(0, 1fr);
		align-items: center;
		gap: 0.4rem;
		min-width: 0;
	}
	.bracket.single {
		grid-template-columns: minmax(0, 1fr);
	}
	.semis {
		display: grid;
		gap: 0.6rem;
		min-width: 0;
	}
	.joins {
		position: relative;
		align-self: stretch;
	}
	.joins i {
		position: absolute;
		left: 0;
		right: 0;
		border: 2px solid var(--stage-line);
		border-left: none;
	}
	.joins i:first-child {
		top: 25%;
		bottom: 50%;
		border-bottom: none;
		border-top-right-radius: 10px;
	}
	.joins i:last-child {
		top: 50%;
		bottom: 25%;
		border-top: 2px solid var(--stage-line);
		border-bottom-right-radius: 10px;
	}
	.table {
		padding: 0.5rem 0.6rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-top: 3px solid var(--stage-line);
		min-width: 0;
	}
	.table.now {
		border-top-color: var(--desk-accent);
		box-shadow: 0 0 0 1px color-mix(in srgb, var(--desk-accent) 40%, transparent);
	}
	.table.done {
		border-top-color: color-mix(in srgb, var(--desk-accent) 50%, var(--stage-line));
	}
	header {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 0.5rem;
		margin-bottom: 0.3rem;
	}
	.title {
		font-weight: 900;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		font-size: 0.85rem;
	}
	.state {
		font-size: 0.64rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.now .state {
		color: var(--desk-accent);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.2rem;
	}
	li {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		padding: 0.2rem 0.4rem;
		border-radius: 6px;
		background: color-mix(in srgb, var(--surface-2) 70%, transparent);
		min-width: 0;
		font-size: 0.85rem;
	}
	li.through {
		background: color-mix(in srgb, var(--up) 12%, var(--surface-2));
	}
	li.champ {
		background: color-mix(in srgb, var(--gold) 22%, var(--surface-2));
		box-shadow: inset 0 0 0 1px var(--gold);
	}
	li.me {
		outline: 1px dashed var(--text-2);
	}
	li.open .name {
		color: var(--text-3);
		font-style: italic;
		font-weight: 600;
	}
	li.filler {
		color: var(--text-3);
	}
	.pos {
		width: 0.9rem;
		color: var(--text-3);
		font-weight: 800;
		font-size: 0.75rem;
	}
	.letter {
		display: grid;
		place-items: center;
		width: 1.2rem;
		height: 1.2rem;
		border-radius: 4px;
		background: var(--c);
		color: #0b0e13;
		font-weight: 900;
		font-size: 0.7rem;
		flex: none;
	}
	.letter.blank {
		background: var(--stage-line);
	}
	.name {
		font-weight: 750;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
		flex: 1;
	}
	.name small {
		font-weight: 600;
		color: var(--text-3);
	}
	.worth {
		font-weight: 800;
		font-size: 0.8rem;
	}
	.go {
		font-size: 0.58rem;
		font-weight: 900;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--up);
	}
	.note {
		margin: 0.3rem 0 0;
		font-size: 0.68rem;
		color: var(--text-3);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	.compact li {
		font-size: 0.78rem;
		padding: 0.12rem 0.35rem;
	}
	@media (max-width: 640px) {
		.bracket {
			grid-template-columns: minmax(0, 1fr);
		}
		.joins {
			display: none;
		}
	}
</style>
