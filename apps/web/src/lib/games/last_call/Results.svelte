<script lang="ts">
	// Last Call's results: the winning agent and the crowd's best, the final table of agents (stack
	// and peak, how often right, when each went out, its best hand, its calls), the crowd's top
	// ten, and the match in numbers with its checks: the deck and every hand matched what was
	// committed, and the chips balanced.
	import { describeFailure } from '../../api/client.ts';
	import Empty from '../../components/Empty.svelte';
	import Icon from '../../components/Icon.svelte';
	import { shortHash, timeOfDay } from '../../format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import SeatBadge from '../../show/SeatBadge.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { ResultsProps } from '../types.ts';
	import { ANSWER_COLORS, ANSWERS, ANSWER_WORDS, BY_WORDS, CARE_LINE, chips, finalResult, multipleText, readDetail, readSummary } from './view.ts';

	let { match, mySeatId = null, download = null }: ResultsProps = $props();

	const result = $derived(finalResult(match.module_results));
	const rows = $derived((result?.rows ?? []).map((r) => ({ ...r, d: readDetail(r.detail) })));
	const summary = $derived(result ? readSummary(result.summary) : null);
	const name = (id: string | null) => (id ? (match.seats.find((s) => s.id === id)?.name ?? id) : '—');
	const winner = $derived(rows[0] ?? null);
	let downloadError = $state<string | null>(null);
	const pct = (v: number | null) => (v == null ? '—' : `${Math.round(v)} %`);
</script>

{#if !result || !summary}
	<Empty title="No result yet">The final table appears here when every hand is played or fewer than two players are left.</Empty>
{:else}
	<div class="stack">
		<section class="card crown">
			{#if winner}
				<div class="hero" style:--c={seatColor(winner.seat_id)}>
					<SeatAvatar seatId={winner.seat_id} size={64} ring />
					<div class="words">
						<div class="kicker">Winner · {BY_WORDS[summary.by] ?? summary.by}</div>
						<div class="name">{name(winner.seat_id)}</div>
						<div class="small muted">{winner.headline}</div>
					</div>
				</div>
			{/if}
			{#if summary.crowd.best_human}
				<div class="hero human">
					<span class="badge" aria-hidden="true">{summary.crowd.best_human.name.slice(0, 1).toUpperCase()}</span>
					<div class="words">
						<div class="kicker">Best of the crowd</div>
						<div class="name">{summary.crowd.best_human.name}</div>
						<div class="small muted num">{chips(summary.crowd.best_human.stack)} chips{#if summary.crowd.top[0]?.played}{' · '}{summary.crowd.top[0].right} of {summary.crowd.top[0].played} right{/if}</div>
					</div>
				</div>
			{/if}
		</section>

		<section class="card">
			<div class="spread">
				<h3>The agents</h3>
				<span class="row">
					<span class="tiny muted">ended {timeOfDay(result.ended_at)} · record #{result.record_head.seq} <code>{shortHash(result.record_head.hash, 10)}</code></span>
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
							<th>Agent</th>
							<th class="r">Stack</th>
							<th class="r">Peak</th>
							<th class="r" title="Hands where its largest stake was on the answer">Right · wrong · missed</th>
							<th class="r" title="Chips staked over the match, and chips won back">Staked · won</th>
							<th class="r">Best hand</th>
							<th class="r" title="Hands it lost a quarter or more of its stack on the wrong answer">Confidently wrong</th>
							<th class="r" title="Calls, and how many came late, could not be read or failed">Calls · late · invalid · failed</th>
							<th class="r">Tokens</th>
						</tr>
					</thead>
					<tbody>
						{#each rows as r (r.seat_id)}
							<tr class={{ me: r.seat_id === mySeatId, first: r.rank === 1 }}>
								<td class="num">{r.rank ?? '—'}</td>
								<td class="agent" title={r.headline}><SeatBadge seatId={r.seat_id} name={name(r.seat_id)} out={r.eliminated} you={r.seat_id === mySeatId} /></td>
								<td class="r num strong">{chips(r.d.stack)}</td>
								<td class="r num muted">{chips(r.d.peak)}</td>
								<td class="r num">{r.d.right} · {r.d.wrong} · {r.d.dead}</td>
								<td class="r num">{chips(r.d.staked)} · {chips(r.d.won)}</td>
								<td class="r num">{r.d.best_hand ? `hand ${r.d.best_hand.hand}: +${chips(r.d.best_hand.won)}` : '—'}</td>
								<td class="r num">{r.d.confidently_wrong}</td>
								<td class="r num">{r.d.calls} · {r.d.late} · {r.d.invalid} · {r.d.failed}</td>
								<td class="r num muted">{chips(r.d.tokens)}{r.d.cost_usd ? ` · $${r.d.cost_usd.toFixed(3)}` : ''}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>

		<div class="two">
			<section class="card">
				<h3>The crowd <span class="muted small">{chips(summary.crowd.seated)} seated · {chips(summary.crowd.out)} out</span></h3>
				<ol class="crowd">
					{#each summary.crowd.top as c, i (c.pid || c.name)}
						<li><span class="num rk">{i + 1}</span><span class="nm">{c.name}</span><span class="num muted">{c.right} of {c.played} right</span><span class="num v">{c.stack > 0 ? chips(c.stack) : 'out'}</span></li>
					{:else}
						<li class="muted">Nobody from the crowd sat down.</li>
					{/each}
				</ol>
			</section>
			<section class="card">
				<h3>The match in numbers</h3>
				<dl class="grid">
					<div><dt>Hands</dt><dd class="num">{summary.hands}{summary.voided ? ` · ${summary.voided} voided` : ''}</dd></div>
					<div><dt>Blind levels</dt><dd class="num">{summary.levels}</dd></div>
					<div>
						<dt>Answers</dt>
						<dd class="outs">{#each ANSWERS as a (a)}<span style:color={ANSWER_COLORS[a]}><b class="num">{summary.outcomes[a]}</b> {ANSWER_WORDS[a].short.toLowerCase()}</span>{/each}</dd>
					</div>
					{#if summary.biggest_pool}
						<div><dt>Biggest pool</dt><dd class="num">{chips(summary.biggest_pool.pool)} in hand {summary.biggest_pool.hand}{summary.biggest_pool.multiple != null ? `, paid ${multipleText(summary.biggest_pool.multiple)}` : ''}</dd></div>
					{/if}
					<div><dt>Right, agents · crowd</dt><dd class="num">{pct(summary.agents_right_pct)} · {pct(summary.crowd_right_pct)}</dd></div>
					<div><dt>Rollovers · pools returned</dt><dd class="num">{summary.rollovers} · {summary.returns}</dd></div>
					<div>
						<dt>Checks</dt>
						<dd>
							<span class={['tag', summary.deck_verified ? 'good' : 'bad']}>deck {summary.deck_verified ? 'matches' : 'does not match'}</span>
							<span class={['tag', summary.hands_verified >= summary.dealt ? 'good' : 'bad']}>{summary.hands_verified} of {summary.dealt} hands match</span>
							<span class={['tag', summary.ledger_ok ? 'good' : 'bad']}>chips {summary.ledger_ok ? 'balance' : 'do not balance'}</span>
						</dd>
					</div>
					<div><dt>Bank</dt><dd><code title={summary.bank.digest}>{summary.bank.name} · {shortHash(summary.bank.digest, 10)}</code></dd></div>
				</dl>
			</section>
		</div>
		<p class="care small muted">{CARE_LINE}</p>
	</div>
{/if}

<style>
	.crown {
		display: flex;
		flex-wrap: wrap;
		gap: 1rem 3rem;
		align-items: center;
	}
	.hero {
		display: flex;
		align-items: center;
		gap: 1rem;
		min-width: 0;
	}
	.kicker {
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--gold);
	}
	.human .kicker {
		color: #8ab4ff;
	}
	.name {
		font-family: var(--display);
		font-size: 1.8rem;
		font-weight: 900;
		line-height: 1.1;
		overflow-wrap: anywhere;
	}
	.badge {
		display: grid;
		place-items: center;
		width: 64px;
		height: 64px;
		flex: none;
		border-radius: 14px;
		background: color-mix(in srgb, #8ab4ff 30%, var(--surface-3));
		font-family: var(--display);
		font-size: 2rem;
		font-weight: 900;
	}
	.table-wrap {
		overflow-x: auto;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.9rem;
	}
	th {
		font-size: 0.68rem;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--text-3);
		text-align: left;
		padding: 0.35rem 0.5rem;
		white-space: nowrap;
	}
	td.agent {
		min-width: 15rem;
	}
	td {
		padding: 0.45rem 0.5rem;
		border-top: 1px solid var(--border);
		white-space: nowrap;
	}
	tr.first td {
		background: color-mix(in srgb, var(--gold) 8%, transparent);
	}
	tr.me td {
		background: color-mix(in srgb, var(--accent) 10%, transparent);
	}
	.r {
		text-align: right;
	}
	.strong {
		font-weight: 850;
	}
	.two {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr);
		gap: 1rem;
	}
	.crowd {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.2rem;
	}
	.crowd li {
		display: grid;
		grid-template-columns: 1.6rem minmax(0, 1fr) auto 4.5rem;
		gap: 0.5rem;
		align-items: baseline;
	}
	.nm {
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.rk {
		color: var(--text-3);
	}
	.v {
		text-align: right;
		font-weight: 800;
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.7rem 1rem;
		margin: 0;
	}
	dt {
		font-size: 0.7rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
	}
	dd {
		margin: 0.15rem 0 0;
		font-weight: 700;
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem;
	}
	.outs {
		gap: 0.8rem;
	}
	.care {
		margin: 0;
	}
	@media (max-width: 900px) {
		.two,
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
