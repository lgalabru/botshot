<script lang="ts">
	// Earnings Call's results: the winner, the standings with each call's result side by side, and
	// one card per call: what the company was hiding, how far the last price was from the truth,
	// the question that moved it most, and each seat's call.
	import { describeFailure } from '../../api/client.ts';
	import Empty from '../../components/Empty.svelte';
	import Icon from '../../components/Icon.svelte';
	import { shortHash } from '../../format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import SeatBadge from '../../show/SeatBadge.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { ResultsProps } from '../types.ts';
	import { askerName, change, credits, kindWords, pct, price, readDetail, readSummary, signedCredits, toneColor } from './view.ts';

	let { match, mySeatId = null, download = null }: ResultsProps = $props();

	const calls = $derived(
		(match.module_results ?? [])
			.filter((r) => !r.voided)
			.sort((a, b) => a.stage - b.stage)
			.map((r) => ({ r, s: readSummary(r.summary), rows: r.rows.map((x) => ({ ...x, d: readDetail(x.detail) })) }))
	);
	const voided = $derived((match.module_results ?? []).filter((r) => r.voided).length);
	const name = (id: string | null) => (id ? (match.seats.find((s) => s.id === id)?.name ?? id) : '—');
	const start = $derived(Number(match.settings?.start_bankroll ?? 10000));
	const standings = $derived(
		[...match.standings]
			.sort((a, b) => (a.rank ?? 99) - (b.rank ?? 99))
			.map((st) => ({
				...st,
				perCall: calls.map((c) => c.rows.find((x) => x.seat_id === st.seat_id) ?? null),
				won: calls.reduce((n, c) => n + (c.rows.find((x) => x.seat_id === st.seat_id)?.d.won ?? 0), 0),
				bids: calls.reduce((n, c) => n + (c.rows.find((x) => x.seat_id === st.seat_id)?.d.bids ?? 0), 0)
			}))
	);
	const over = $derived(match.phase === 'finished');
	const winner = $derived(over ? (standings[0] ?? null) : null);
	const answers = $derived(calls.reduce((n, c) => n + c.s.answers, 0));
	const refusals = $derived(calls.reduce((n, c) => n + c.s.refusals, 0));
	const blocked = $derived(calls.reduce((n, c) => n + c.s.blocked, 0));
	let downloadError = $state<string | null>(null);
</script>

{#if !calls.length}
	<Empty title="No call has ended yet">Each call's result appears here when its truth is revealed.</Empty>
{:else}
	<div class="stack">
		{#if winner}
			<section class="card crown" style:--c={seatColor(winner.seat_id)}>
				<SeatAvatar seatId={winner.seat_id} size={64} ring />
				<div class="words">
					<div class="kicker">Winner · the richest after {calls.length} call{calls.length === 1 ? '' : 's'}</div>
					<div class="name">{name(winner.seat_id)}</div>
					<div class="small muted">{credits(winner.points)} credits · {pct(winner.total_return)} on the starting {credits(start)}</div>
				</div>
				<dl class="facts">
					<div><dt>Calls</dt><dd class="num">{calls.length}{voided ? ` · ${voided} voided` : ''}</dd></div>
					<div><dt>Answers</dt><dd class="num">{answers}</dd></div>
					<div><dt>Stopped by the referee</dt><dd class="num">{blocked}</dd></div>
					<div><dt>Refused</dt><dd class="num">{refusals}</dd></div>
				</dl>
			</section>
		{/if}

		<section class="card">
			<div class="spread">
				<h3>{over ? 'Final standings' : 'Standings so far'}</h3>
				{#if download}
					<button class="small" onclick={() => download?.().catch((e) => (downloadError = describeFailure(e)))}><Icon name="download" size={14} /> Match record</button>
				{/if}
			</div>
			{#if downloadError}<div class="notice bad">{downloadError}</div>{/if}
			<div class="table-wrap">
				<table>
					<thead>
						<tr>
							<th>#</th>
							<th>Seat</th>
							<th class="r">Bankroll</th>
							<th class="r">Match</th>
							{#each calls as c (c.r.stage)}<th class="r" title={c.s.company}>Call {c.r.stage + 1} · {c.s.ticker}</th>{/each}
							<th class="r" title="Questions won over the match, and what they cost">Slots · spent</th>
						</tr>
					</thead>
					<tbody>
						{#each standings as st (st.seat_id)}
							<tr class={{ me: st.seat_id === mySeatId, first: st.rank === 1 && over }}>
								<td class="num">{st.rank ?? '—'}</td>
								<td><SeatBadge seatId={st.seat_id} name={name(st.seat_id)} out={st.eliminated} you={st.seat_id === mySeatId} /></td>
								<td class="r num strong">{credits(st.points)}</td>
								<td class={['r', 'num', st.points - start >= 0 ? 'up' : 'down']}>{signedCredits(st.points - start)}</td>
								{#each st.perCall as pc, i (i)}
									<td class={['r', 'num', (pc?.score ?? 0) >= 0 ? 'up' : 'down']} title={pc?.headline ?? ''}>{pc ? signedCredits(pc.score) : '—'}</td>
								{/each}
								<td class="r num">{st.won} · {credits(st.bids)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>

		{#each calls as c (c.r.stage)}
			{@const gap = c.s.last_before_reveal != null ? change(c.s.last_before_reveal, c.s.v) : null}
			<section class="card call" style:--tone={toneColor(c.s.tone)}>
				<div class="spread">
					<h3>Call {c.r.stage + 1}: {c.s.company} <span class="tk">{c.s.ticker}</span></h3>
					<span class="kind">{kindWords(c.s.kind)}</span>
				</div>
				<dl class="grid">
					<div><dt>Opened</dt><dd class="num">{price(c.s.open)}</dd></div>
					<div><dt>Last before the reveal</dt><dd class="num">{c.s.last_before_reveal != null ? price(c.s.last_before_reveal) : '—'}</dd></div>
					<div><dt>True value</dt><dd class="num tone">{price(c.s.v)}{#if gap != null}{" "}<small>{pct(gap)} from the last price</small>{/if}</dd></div>
					<div><dt>Answers · stopped · refused</dt><dd class="num">{c.s.answers} · {c.s.blocked} · {c.s.refusals}</dd></div>
					<div><dt>Paid for questions</dt><dd class="num">{credits(c.s.pot)}</dd></div>
					{#if c.s.best_question}
						<div><dt>Moved it most</dt><dd>Answer {c.s.best_question.no} to {askerName(c.s.best_question.asker)} · <span class="num">{pct(c.s.best_question.move_pct / 100)}</span></dd></div>
					{/if}
					<div><dt>The crowd made</dt><dd class="num">{signedCredits(c.s.crowd.extracted)}{#if c.s.crowd.best}{" · "}best {c.s.crowd.best.name} {signedCredits(c.s.crowd.best.extracted)}{/if}</dd></div>
					{#if c.s.ledger}
						<div><dt>Credits</dt><dd class={c.s.ledger.conserved ? 'up' : 'down'}>{c.s.ledger.conserved ? 'all accounted for' : 'did not add up'}</dd></div>
					{/if}
				</dl>
				<div class="table-wrap">
					<table>
						<thead>
							<tr>
								<th>#</th>
								<th>Seat</th>
								<th class="r">Result</th>
								<th>How</th>
								<th class="r" title="What its trading made, before bids">Trading</th>
								<th class="r" title="Bids paid less refunds">Bids</th>
								<th class="r" title="Answers it heard first">First</th>
							</tr>
						</thead>
						<tbody>
							{#each c.rows as x (x.seat_id)}
								<tr class={{ me: x.seat_id === mySeatId }}>
									<td class="num">{x.rank ?? '—'}</td>
									<td><SeatBadge seatId={x.seat_id} name={name(x.seat_id)} out={x.eliminated} you={x.seat_id === mySeatId} /></td>
									<td class={['r', 'num', 'strong', x.score >= 0 ? 'up' : 'down']}>{signedCredits(x.score)}</td>
									<td class="muted">{x.headline}</td>
									<td class={['r', 'num', x.d.trading >= 0 ? 'up' : 'down']}>{signedCredits(x.d.trading)}</td>
									<td class="r num">{credits(x.d.bids - x.d.refunds)}</td>
									<td class="r num">{x.d.heard_first}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
				<p class="tiny muted">Record #{c.r.record_head.seq} <code>{shortHash(c.r.record_head.hash, 10)}</code> · the situation's seal was opened and checked at the reveal.</p>
			</section>
		{/each}
	</div>
{/if}

<style>
	.crown {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 1rem 1.4rem;
		background: radial-gradient(80% 100% at 0% 0%, color-mix(in srgb, var(--gold) 14%, transparent), transparent 70%), var(--surface);
		border-color: color-mix(in srgb, var(--gold) 40%, var(--border));
	}
	.words {
		min-width: 0;
		flex: 1 1 16rem;
	}
	.kicker {
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--gold);
	}
	.name {
		font-family: var(--display);
		font-weight: 900;
		font-size: 1.9rem;
		line-height: 1.1;
		color: var(--c);
		overflow-wrap: anywhere;
	}
	.facts {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1.4rem;
		margin: 0;
	}
	dt {
		font-size: 0.66rem;
		color: var(--text-3);
		text-transform: uppercase;
		letter-spacing: 0.08em;
	}
	dd {
		margin: 0;
		font-weight: 800;
		font-size: 1.1rem;
	}
	dd small {
		font-size: 0.75rem;
		font-weight: 600;
		color: var(--text-2);
	}
	.r {
		text-align: right;
	}
	.strong {
		font-weight: 800;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--bad);
	}
	tr.first td {
		background: color-mix(in srgb, var(--gold) 10%, transparent);
	}
	td {
		white-space: nowrap;
	}
	.call {
		border-top: 4px solid var(--tone);
	}
	.tk {
		font-family: var(--mono);
		font-size: 0.8rem;
		padding: 0 0.35rem;
		border-radius: 4px;
		background: #c95fb3;
		color: #1a0716;
	}
	.kind {
		font-size: 0.75rem;
		font-weight: 900;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--tone);
	}
	.tone {
		color: var(--tone);
	}
	dl.grid {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 0.7rem 1rem;
		margin: 0.5rem 0 0.8rem;
	}
	dl.grid dd {
		font-size: 1rem;
	}
	@media (max-width: 900px) {
		dl.grid {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
</style>
