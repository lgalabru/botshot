<script lang="ts">
	import type { MatchView, SeatId, StageResult } from '../api/types.ts';
	import Empty from '../components/Empty.svelte';
	import Icon from '../components/Icon.svelte';
	import { ordinal, pct, shortHash, spread, timeOfDay, usd } from '../format.ts';
	import { seatName } from '../live/model.ts';
	import Bracket from './Bracket.svelte';

	let {
		match,
		mySeatId = null,
		download = null
	}: {
		match: MatchView;
		mySeatId?: SeatId | null;
		/** Organizers only: fetches the match record. */
		download?: (() => Promise<void>) | null;
	} = $props();

	let downloading = $state(false);
	let downloadError = $state<string | null>(null);
	const uid = $props.id();

	async function getRecord() {
		if (!download) return;
		downloading = true;
		downloadError = null;
		try {
			await download();
		} catch (error) {
			downloadError = error instanceof Error ? error.message : 'The record could not be downloaded.';
		} finally {
			downloading = false;
		}
	}

	const results = $derived([...match.results].reverse());
	const isFp = $derived(match.game === 'fine_print');
	const champion = $derived(match.bracket?.champion ?? null);

	function legsFor(result: StageResult, index: number) {
		return result.pairings.find((p) => p.index === index)?.legs ?? [];
	}
</script>

<div class="results stack">
	{#if match.phase === 'finished'}
		<div class="notice good">
			<Icon name="flag" />
			<div>
				<strong>Final.</strong>
				{#if champion}
					{seatName(match, champion)} wins the bracket.
				{:else if match.standings[0]}
					{@const [top, next] = match.standings}
					{seatName(match, top.seat_id)} wins with {top.points} points{#if next?.points === top.points}, level with {seatName(match, next.seat_id)} and ahead on total return{/if}.
				{/if}
			</div>
		</div>
	{/if}

	{#if match.standings.length}
		<section class="card" aria-labelledby="{uid}-st">
			<h3 id="{uid}-st">Standings{match.phase === 'finished' ? '' : ' so far'}</h3>
			<div class="table-wrap">
				<table>
					<thead>
						<tr>
							<th class="r">Place</th>
							<th>Seat</th>
							<th class="r">{isFp ? 'Points' : 'Rounds won'}</th>
							{#if isFp}<th class="r">Total return</th>{/if}
							{#if !isFp}<th>Status</th>{/if}
						</tr>
					</thead>
					<tbody>
						{#each match.standings as s (s.seat_id)}
							<tr class={{ mine: s.seat_id === mySeatId }}>
								<td class="r num">{ordinal(s.rank)}</td>
								<td>{seatName(match, s.seat_id)}{#if s.seat_id === mySeatId}{' '}<span class="tag info">you</span>{/if}</td>
								<td class="r num">{s.points}</td>
								{#if isFp}<td class="r num">{pct(s.total_return)}</td>{/if}
								{#if !isFp}<td>{#if s.seat_id === champion}<span class="tag good">champion</span>{:else if s.eliminated}<span class="tag">out</span>{:else}<span class="tag info">in</span>{/if}</td>{/if}
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>
	{/if}

	{#if match.bracket && !isFp}
		<section class="card">
			<h3>Bracket</h3>
			<Bracket bracket={match.bracket} {match} {mySeatId} />
		</section>
	{/if}

	{#if results.length === 0}
		<Empty title="No results yet">Each {match.stage_label.toLowerCase()} appears here when it ends.</Empty>
	{/if}

	{#each results as result (result.stage)}
		<section class="card" aria-labelledby="{uid}-r{result.stage}">
			<div class="spread">
				<h3 id="{uid}-r{result.stage}">{result.label}</h3>
				<span class="tiny muted">ended {timeOfDay(result.ended_at)}</span>
			</div>
			<p class="tiny muted">
				Scenario <strong>{result.scenario}</strong> · seed <code>{result.seed}</code> · record frame {result.record_head.seq}, <code title={result.record_head.hash}>{shortHash(result.record_head.hash)}</code>
			</p>
			{#if isFp}
				<div class="table-wrap">
					<table>
						<thead>
							<tr>
								<th class="r">Rank</th>
								<th>Seat</th>
								<th class="r">Points</th>
								<th class="r">Mean</th>
								<th class="r">Spread</th>
								<th>Runs</th>
								<th>Note</th>
							</tr>
						</thead>
						<tbody>
							{#each result.rows as row (row.seat_id)}
								<tr class={{ mine: row.seat_id === mySeatId, unranked: !row.ranked }}>
									<td class="r num">{row.rank ?? '—'}</td>
									<td>{seatName(match, row.seat_id)}</td>
									<td class="r num">{row.points}</td>
									<td class="r num">{row.runs.length ? pct(row.mean_return) : '—'}</td>
									<td class="r num muted">{row.runs.length ? spread(row.spread) : '—'}</td>
									<td class="small num">
										{#each row.runs as run (run.arena_id)}
											<span class="run" title={`run ${run.run}: ${run.fills} fills, ${run.decisions.accepted} decisions, ${run.decisions.rejected} refused, ${run.decisions.late} late`}>
												{pct(run.return, 1)}{#if run.status !== 'done'}{' '}({run.status}){/if}{#if run.audit_failures.length}{' '}<span class="tag bad">audit failed</span>{/if}
											</span>
										{/each}
									</td>
									<td class="small muted">{row.note ?? ''}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{:else}
				<div class="pairings">
					{#each result.pairings.filter((p) => p.decided_by !== 'bye' || p.seats.some(Boolean)) as p (p.index)}
						<div class="pairing">
							<div class="spread">
								<strong>
									{seatName(match, p.seats[0])} <span class="muted">vs</span> {p.seats[1] ? seatName(match, p.seats[1]) : 'bye'}
								</strong>
								{#if p.winner}<span class="tag good"><Icon name="check" size={12} /> {seatName(match, p.winner)}{p.decided_by && p.decided_by !== 'bye' ? `, on ${p.decided_by.replace('_', ' ')}` : ' (bye)'}</span>{/if}
							</div>
							{#if legsFor(result, p.index).length}
								<div class="table-wrap">
									<table>
										<thead><tr><th>Leg</th><th>Seat</th><th>Knocked out</th><th class="r">Final value</th><th class="r">Charge</th><th class="r">Score</th></tr></thead>
										<tbody>
											{#each legsFor(result, p.index) as leg (leg.leg)}
												{#each leg.results as r (r.arena_id)}
													<tr>
														<td class="num">{leg.leg}</td>
														<td>{seatName(match, r.seat_id)}</td>
														<td>{#if r.knocked_out}<span class="tag bad">step {r.knocked_out_step}</span>{:else}<span class="muted">no</span>{/if}</td>
														<td class="r num">{usd(r.final_equity)}</td>
														<td class="r num muted">{usd(r.charge)}</td>
														<td class="r num">{usd(r.score)}</td>
													</tr>
												{/each}
											{/each}
										</tbody>
									</table>
								</div>
							{/if}
						</div>
					{/each}
				</div>
			{/if}
		</section>
	{/each}

	<section class="card record">
		<div class="spread">
			<div>
				<h3>Match record</h3>
				{#if match.record_head}
					<p class="small muted">
						Head: frame <span class="num">{match.record_head.seq}</span>, hash <code class="hash">{match.record_head.hash}</code>
					</p>
				{:else}
					<p class="small muted">Nothing recorded yet.</p>
				{/if}
			</div>
			{#if download}
				<button type="button" onclick={getRecord} disabled={downloading}>
					<Icon name="download" />
					{downloading ? 'Downloading…' : 'Download record'}
				</button>
			{/if}
		</div>
		{#if downloadError}<p class="small" style="color: var(--bad)">{downloadError}</p>{/if}
	</section>
</div>

<style>
	.results .card + .card {
		margin-top: 0;
	}
	tr.mine td {
		background: var(--info-bg);
	}
	tr.unranked td {
		color: var(--text-2);
	}
	.run {
		display: inline-block;
		margin-right: 0.6rem;
	}
	.pairings {
		display: grid;
		gap: 1rem;
	}
	.pairing {
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		padding: 0.6rem;
	}
	.hash {
		word-break: break-all;
	}
</style>
