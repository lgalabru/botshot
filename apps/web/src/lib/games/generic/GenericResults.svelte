<script lang="ts">
	// Results of a module game from `ModuleStageResult` (docs/platform.md, section 7): overall
	// standings, then every stage newest first, each row with its seat, rank, score and headline.
	import { describeFailure } from '../../api/client.ts';
	import Empty from '../../components/Empty.svelte';
	import Icon from '../../components/Icon.svelte';
	import JsonInspector from '../../components/JsonInspector.svelte';
	import { ordinal, shortHash, timeOfDay } from '../../format.ts';
	import { compact } from '../../show/format.ts';
	import SeatBadge from '../../show/SeatBadge.svelte';
	import type { ResultsProps } from '../types.ts';

	let { match, mySeatId = null, download = null }: ResultsProps = $props();

	const stages = $derived([...(match.module_results ?? [])].reverse());
	const name = (id: string) => match.seats.find((s) => s.id === id)?.name ?? id;
	const standings = $derived([...match.standings].sort((a, b) => (a.rank ?? 1e9) - (b.rank ?? 1e9)));
	let downloadError = $state<string | null>(null);
</script>

<div class="stack">
	{#if standings.length}
		<section class="card">
			<div class="spread">
				<h3>{match.phase === 'finished' ? 'Final standings' : 'Standings so far'}</h3>
				{#if download}
					<button class="small" onclick={() => download?.().catch((e) => (downloadError = describeFailure(e)))}><Icon name="download" size={14} /> Match record</button>
				{/if}
			</div>
			{#if downloadError}<div class="notice bad">{downloadError}</div>{/if}
			<ol class="podium">
				{#each standings as s, i (s.seat_id)}
					<li class={['place', { first: i === 0 && match.phase === 'finished', out: s.eliminated, me: s.seat_id === mySeatId }]}>
						<span class="rank">{ordinal(s.rank)}</span>
						<SeatBadge seatId={s.seat_id} name={name(s.seat_id)} out={s.eliminated} you={s.seat_id === mySeatId} />
						<span class="pts num">{compact(s.points)}</span>
					</li>
				{/each}
			</ol>
		</section>
	{/if}

	{#each stages as r (r.stage)}
		<section class="card">
			<div class="spread">
				<h3>{r.label}{#if r.voided}{' '}<span class="tag warn">void</span>{/if}</h3>
				<span class="tiny muted">ended {timeOfDay(r.ended_at)} · record #{r.record_head.seq} <code>{shortHash(r.record_head.hash, 10)}</code></span>
			</div>
			<div class="table-wrap">
				<table>
					<thead><tr><th>Rank</th><th>Seat</th><th class="r">Score</th><th>Headline</th></tr></thead>
					<tbody>
						{#each r.rows as row (row.seat_id)}
							<tr class={{ me: row.seat_id === mySeatId }}>
								<td class="num">{row.rank ?? '—'}</td>
								<td><SeatBadge seatId={row.seat_id} name={name(row.seat_id)} out={row.eliminated} you={row.seat_id === mySeatId} />{#if row.eliminated}{' '}<span class="tag bad">eliminated</span>{/if}</td>
								<td class="r">{compact(row.score)}</td>
								<td class="small">{row.headline}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			{#if r.summary != null && !(typeof r.summary === 'object' && Object.keys(r.summary).length === 0)}
				<details><summary class="small">Stage summary</summary><JsonInspector value={r.summary} /></details>
			{/if}
		</section>
	{:else}
		<Empty title="No results yet">Each {match.stage_label.toLowerCase()} adds its results here when it ends.</Empty>
	{/each}
</div>

<style>
	.stack .card + .card {
		margin-top: 0;
	}
	.podium {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
	}
	.place {
		display: grid;
		grid-template-columns: 3rem minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.75rem;
		padding: 0.45rem 0.7rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
	}
	.first {
		background: linear-gradient(90deg, color-mix(in srgb, var(--gold) 24%, transparent), transparent);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--gold) 50%, transparent);
	}
	.rank {
		font-weight: 800;
		font-variant-numeric: tabular-nums;
	}
	.first .rank {
		color: var(--gold);
	}
	.pts {
		font-weight: 750;
		font-size: 1.05rem;
	}
	.out {
		opacity: 0.6;
	}
	.me {
		outline: 1px solid var(--border-strong);
	}
	tr.me td {
		background: var(--surface-2);
	}
	details summary {
		cursor: pointer;
		margin-top: 0.5rem;
	}
</style>
