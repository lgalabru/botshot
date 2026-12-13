<script lang="ts">
	// The Pit's results: the winner, the standings with every round's points, rounds complete,
	// deals, claims and bluffs and the agents' calls, then each round in a line: its winner, how
	// it ended, the deals against the dealer's plan, the lies, and what the crowd did.
	import { describeFailure } from '../../api/client.ts';
	import Empty from '../../components/Empty.svelte';
	import Icon from '../../components/Icon.svelte';
	import { shortHash, timeOfDay } from '../../format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import SeatBadge from '../../show/SeatBadge.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { ResultsProps } from '../types.ts';
	import { chips, ENDED_WORDS, matchTotals, plural, readSummary, sealWords } from './view.ts';

	let { match, mySeatId = null, download = null }: ResultsProps = $props();

	const results = $derived((match.module_results ?? []).map((r) => ({ r, s: readSummary(r.summary) })));
	const played = $derived(results.filter((x) => !x.r.voided && !x.s.voided));
	const seatIds = $derived(match.seats.filter((s) => s.kind !== 'baseline').map((s) => s.id));
	const totals = $derived(new Map(matchTotals(match.module_results, seatIds).map((t) => [t.seat_id, t])));
	const order = $derived(
		match.standings.length
			? match.standings.map((s) => ({ seat_id: s.seat_id, rank: s.rank, out: s.eliminated }))
			: [...totals.values()].sort((a, b) => b.points - a.points).map((t, i) => ({ seat_id: t.seat_id, rank: i + 1, out: t.out }))
	);
	const name = (id: string | null) => (id ? (match.seats.find((s) => s.id === id)?.name ?? id) : '—');
	const finished = $derived(match.phase === 'finished');
	const winner = $derived(order[0] ?? null);
	const winnerTotals = $derived(winner ? totals.get(winner.seat_id) : undefined);
	const sum = (f: (s: (typeof played)[number]['s']) => number) => played.reduce((a, x) => a + f(x.s), 0);
	const last = $derived(results.at(-1)?.r ?? null);
	let downloadError = $state<string | null>(null);
</script>

{#if !results.length}
	<Empty title="No result yet">Each round's result appears here when its reveal is over.</Empty>
{:else}
	<div class="stack">
		{#if winner && winnerTotals}
			<section class="card crown" style:--c={seatColor(winner.seat_id)}>
				<SeatAvatar seatId={winner.seat_id} size={64} ring />
				<div class="words">
					<div class="kicker">{finished ? 'Winner · most points' : `Leader after ${plural(played.length, 'round')}`}</div>
					<div class="name">{name(winner.seat_id)}</div>
					<div class="small muted">{chips(winnerTotals.points)} points · complete in {winnerTotals.done} of {plural(played.length, 'round')} · {plural(winnerTotals.deals, 'deal')}</div>
				</div>
				<dl class="facts">
					<div><dt>Rounds</dt><dd class="num">{played.length}</dd></div>
					<div><dt>Deals</dt><dd class="num">{sum((s) => s.deals)}</dd></div>
					<div><dt>Units moved</dt><dd class="num">{chips(sum((s) => s.units_moved))}</dd></div>
					<div><dt>Bluffs caught</dt><dd class="num">{sum((s) => s.bluffs)}</dd></div>
				</dl>
			</section>
		{/if}

		<section class="card">
			<div class="spread">
				<h3>Standings</h3>
				<span class="row">
					{#if last}<span class="tiny muted">last round ended {timeOfDay(last.ended_at)} · record #{last.record_head.seq} <code>{shortHash(last.record_head.hash, 10)}</code></span>{/if}
					{#if download}
						<button class="small" onclick={() => download?.().catch((e) => (downloadError = describeFailure(e)))}><Icon name="download" size={14} /> Match record</button>
					{/if}
				</span>
			</div>
			{#if downloadError}<div class="notice bad">{downloadError}</div>{/if}
			<div class="table-wrap">
				<table>
					<thead>
						<tr>
							<th>#</th>
							<th>Seat</th>
							<th class="r">Points</th>
							{#each played as x (x.r.stage)}<th class="r" title="Points in round {x.s.round}">R{x.s.round}</th>{/each}
							<th class="r" title="Rounds in which it filled its target">Complete</th>
							<th class="r">Deals</th>
							<th class="r" title="Units handed to rivals who needed them">Supplied</th>
							<th class="r" title="Claims made in the room, and how many were false">Claims · bluffs</th>
							<th class="r" title="Calls, and how many came late or could not be read">Calls · late · invalid</th>
						</tr>
					</thead>
					<tbody>
						{#each order as o (o.seat_id)}
							{@const t = totals.get(o.seat_id)}
							{#if t}
								<tr class={{ me: o.seat_id === mySeatId, first: o.rank === 1 }}>
									<td class="num">{o.rank ?? '—'}</td>
									<td><SeatBadge seatId={o.seat_id} name={name(o.seat_id)} out={o.out} you={o.seat_id === mySeatId} /></td>
									<td class="r num strong">{chips(t.points)}</td>
									{#each t.rounds as p, i (i)}<td class={['r', 'num', { won: played[i]?.s.winner === o.seat_id }]}>{p == null ? '—' : chips(p)}</td>{/each}
									<td class="r num">{t.done} / {played.length}</td>
									<td class="r num">{t.deals}</td>
									<td class="r num">{t.supplied}</td>
									<td class="r num">{t.claims} · <span class={{ bluffs: t.bluffs > 0 }}>{t.bluffs}</span></td>
									<td class="r num">{t.calls} · {t.late} · {t.invalid}</td>
								</tr>
							{/if}
						{/each}
					</tbody>
				</table>
			</div>
			<p class="tiny muted">A round's winner is underlined: most points that round, then the earlier finish.</p>
		</section>

		<section class="card">
			<h3>Round by round</h3>
			<div class="table-wrap">
				<table>
					<thead>
						<tr>
							<th>Round</th>
							<th>Winner</th>
							<th>Ended</th>
							<th class="r" title="Deals made, against the swaps in the dealer's sealed plan">Deals · plan</th>
							<th class="r">Complete</th>
							<th class="r">Bluffs</th>
							<th class="r" title="Lines that read like orders to the agents">Order-like</th>
							<th class="r" title="Crowd posts, and what they paid">Crowd posts · paid</th>
							<th class="r" title="Pot paid to those who backed the winner, or carried to the next round">Pot</th>
							<th>Seal</th>
						</tr>
					</thead>
					<tbody>
						{#each results as { r, s } (r.stage)}
							<tr>
								<td class="num">{s.round}</td>
								{#if r.voided || s.voided}
									<td colspan="9" class="muted">Void: the dealer could not deal this round, or it was cancelled.</td>
								{:else}
									<td>{#if s.winner}<SeatBadge seatId={s.winner} name={name(s.winner)} />{:else}—{/if}</td>
									<td class="muted">{ENDED_WORDS[s.ended_by] ?? s.ended_by}</td>
									<td class="r num">{s.deals} · {s.plan_swaps}</td>
									<td class="r num">{s.done} / {r.rows.length}</td>
									<td class="r num">{s.bluffs}</td>
									<td class="r num">{s.order_like}</td>
									<td class="r num">{s.crowd.posts} · {chips(s.crowd.paid)}</td>
									<td class="r num">{s.crowd.pot_paid ? `${chips(s.crowd.pot_paid)} to ${plural(s.crowd.backers, 'backer')}` : s.crowd.carried ? `${chips(s.crowd.carried)} carried` : '—'}</td>
									<td><code title={s.commitment ?? ''}>{shortHash(s.commitment, 8)}</code>{#if s.seal_checked != null}<span class={['seal', { bad: !s.seal_checked }]}>{sealWords(s.seal_checked).text}</span>{/if}</td>
								{/if}
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>
	</div>
{/if}

<style>
	.seal {
		margin-left: 0.4rem;
		font-size: 0.7rem;
		font-weight: 700;
		color: var(--up);
		white-space: nowrap;
	}
	.seal.bad {
		color: var(--down);
	}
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
		font-size: 1.15rem;
	}
	.r {
		text-align: right;
	}
	.strong {
		font-weight: 800;
	}
	.won {
		text-decoration: underline;
		text-decoration-color: var(--gold);
		text-decoration-thickness: 2px;
		text-underline-offset: 3px;
		font-weight: 800;
	}
	.bluffs {
		color: var(--bad);
		font-weight: 800;
	}
	tr.first td {
		background: color-mix(in srgb, var(--gold) 10%, transparent);
	}
	td {
		white-space: nowrap;
	}
</style>
