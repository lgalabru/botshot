<script lang="ts">
	// The result: the best reader, then every reader in order with its round-by-round scores, its
	// file's size, its calls and faults, the busts it called and its false alarms; then the match
	// in numbers (insiders drawn and busted, the pot) with every insider round by round, and the
	// crowd's top traders.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { assignSeats, seatColor } from '../../show/seats.ts';
	import type { ResultsProps } from '../types.ts';
	import { credits, finalResult, kib, readDetail, readSummary, scoreText, SHORT, signedWhole } from './view.ts';

	let { match, mySeatId = null, download = null }: ResultsProps = $props();

	// The summary names a company by its index; its ticker is shown when known, as the game
	// lists them (docs/games/paper-trail.md, section 2), else its number.
	const TICKERS = ['HALO', 'MRSH', 'KITE', 'PLUM', 'VOLT', 'ORCA'];
	const ticker = (c: number) => TICKERS[c] ?? `#${c + 1}`;

	const result = $derived(finalResult(match.module_results));
	const summary = $derived(result ? readSummary(result.summary) : null);
	const name = (id: string) => match.seats.find((s) => s.id === id)?.name ?? id;
	const rows = $derived(
		(result?.rows ?? [])
			.map((r) => ({ row: r, d: readDetail(r.detail) }))
			.sort((a, b) => (a.row.rank ?? 99) - (b.row.rank ?? 99))
	);
	$effect(() => assignSeats(match.seats.map((s) => s.id)));
	const winner = $derived(rows.find((r) => r.row.rank === 1) ?? null);
	const rounds = $derived(Math.max(0, ...rows.map((r) => r.d.round_scores.length)));
</script>

{#if !result}
	<p class="muted">No result yet: the match has not finished.</p>
{:else}
	<div class="results">
		{#if winner}
			<section class="hero" style:--c={seatColor(winner.row.seat_id)}>
				<SeatAvatar seatId={winner.row.seat_id} size={64} ring />
				<div class="hw">
					<span class="eyebrow">The best reader</span>
					<h2>{name(winner.row.seat_id)}</h2>
					<p class="num">{winner.row.headline}</p>
				</div>
				{#if summary?.people[0]}
					<div class="top">
						<span class="eyebrow">Top trader</span>
						<b>{summary.people[0].name}</b>
						<span class="num up">{signedWhole(summary.people[0].profit)}</span>
					</div>
				{/if}
			</section>
		{/if}

		<section class="panel" aria-label="The readers">
			<h3>The readers</h3>
			<div class="scroll">
				<table>
					<thead>
						<tr>
							<th>#</th><th>Reader</th>
							{#each Array.from({ length: rounds }, (_, i) => i) as i (i)}<th class="r x">R{i + 1}</th>{/each}
							<th class="r">Score</th><th class="r x">File</th><th class="r x">Busts called</th><th class="r x">False alarms</th><th class="r x">Calls</th><th class="r x">Faults</th>
						</tr>
					</thead>
					<tbody>
						{#each rows as { row, d } (row.seat_id)}
							<tr class={{ me: row.seat_id === mySeatId, out: row.eliminated, win: row.rank === 1 }}>
								<td class="num">{row.rank ?? '–'}</td>
								<td><div class="who"><SeatAvatar seatId={row.seat_id} size={22} out={row.eliminated} /> <span>{name(row.seat_id)}</span></div></td>
								{#each Array.from({ length: rounds }, (_, i) => i) as i (i)}
									{@const v = d.round_scores[i] ?? 0}
									<td class={['r', 'num', 'x', v > 0 ? 'up' : v < 0 ? 'down' : '']}>{scoreText(v)}</td>
								{/each}
								<td class="r num"><b>{scoreText(row.score)}</b></td>
								<td class="r num x">{kib(d.bytes)}</td>
								<td class="r num x">{d.busts_joined}</td>
								<td class="r num x">{d.false_alarms ?? '–'}</td>
								<td class="r num x">{d.calls.toLocaleString('en-US')}</td>
								<td class="r num x">{d.late + d.invalid + d.failed}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>

		{#if summary}
			<div class="cols">
				<section class="panel" aria-label="The insiders">
					<h3>The insiders <span class="muted num">{summary.insiders.total} drawn · {summary.insiders.busted} busted · {summary.insiders.people} people · {summary.insiders.auto} chosen for them</span></h3>
					<table>
						<thead><tr><th>Round</th><th>Trader</th><th class="x">Who</th><th>News</th><th class="r">Outcome</th></tr></thead>
						<tbody>
							{#each summary.insider_list as i (`${i.round}-${i.slot}`)}
								<tr>
									<td class="num">{i.round}</td>
									<td class="num"><b>{i.trader}</b></td>
									<td class="x">{i.kind === 'person' ? 'a person' : `simulated${i.style ? `, ${i.style}` : ''}`}{i.by === 'auto' ? ', chosen for them' : ''}</td>
									<td>{ticker(i.company)} · {SHORT[i.event]}</td>
									<td class={['r', i.busted ? 'down' : 'up']}>{i.busted ? 'Busted' : 'Got away'}</td>
								</tr>
							{:else}
								<tr><td colspan="5" class="muted">Nobody was drawn.</td></tr>
							{/each}
						</tbody>
					</table>
					<p class="small num pot">Pot: {credits(summary.pot.forfeited)} forfeited, {credits(summary.pot.paid)} paid to the crowd. {summary.ledger_ok ? 'Every ledger check balanced.' : 'A ledger check failed.'}</p>
				</section>
				<section class="panel" aria-label="The crowd">
					<h3>The crowd <span class="muted">by final cash</span></h3>
					<table>
						<thead><tr><th>#</th><th>Trader</th><th class="r">Profit</th><th class="r x">Rounds</th></tr></thead>
						<tbody>
							{#each summary.people.slice(0, 12) as p (p.rank)}
								<tr>
									<td class="num">{p.rank}</td>
									<td>{p.name} <small class="muted num">{p.trader}{p.insider_rounds.length ? ` · insider in ${p.insider_rounds.join(', ')}` : ''}{p.busted.length ? ' · busted' : ''}</small></td>
									<td class={['r', 'num', p.profit > 0 ? 'up' : p.profit < 0 ? 'down' : '']}>{signedWhole(p.profit)}</td>
									<td class="r num x">{p.rounds_traded}</td>
								</tr>
							{:else}
								<tr><td colspan="4" class="muted">Nobody in the crowd traded.</td></tr>
							{/each}
						</tbody>
					</table>
				</section>
			</div>
		{/if}
		{#if download}<button class="small" onclick={download}>Download the match record</button>{/if}
	</div>
{/if}

<style>
	.results {
		display: grid;
		gap: 1rem;
		container: ptres / inline-size;
	}
	.hero {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		gap: 1rem;
		align-items: center;
		padding: 1rem 1.2rem;
		border-radius: var(--radius);
		background: linear-gradient(135deg, color-mix(in srgb, var(--gold) 22%, var(--surface)), var(--surface) 60%);
		border: 2px solid var(--gold);
	}
	.eyebrow {
		font-size: 0.7rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--gold);
	}
	h2 {
		margin: 0.1rem 0;
		font-family: var(--display);
		font-size: 2rem;
		overflow-wrap: anywhere;
	}
	.hw p {
		margin: 0;
		color: var(--text-2);
	}
	.top {
		display: grid;
		justify-items: end;
		gap: 0.1rem;
	}
	.top b {
		font-size: 1.2rem;
	}
	.panel {
		padding: 0.8rem 0.9rem;
		border-radius: var(--radius);
		background: var(--surface);
		border: 1px solid var(--border);
		min-width: 0;
	}
	h3 {
		margin: 0 0 0.5rem;
		font-size: 0.9rem;
		display: flex;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.4rem;
	}
	.scroll {
		overflow-x: auto;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.86rem;
	}
	th,
	td {
		padding: 0.3rem 0.45rem;
		text-align: left;
		border-bottom: 1px solid var(--border);
		white-space: nowrap;
	}
	th {
		font-size: 0.72rem;
		color: var(--text-3);
		font-weight: 800;
	}
	.r {
		text-align: right;
	}
	.pot {
		margin: 0.6rem 0 0;
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		max-width: 20rem;
	}
	.who span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	tr.win td {
		background: color-mix(in srgb, var(--gold) 10%, transparent);
	}
	tr.me td {
		outline: 1px solid var(--accent);
	}
	tr.out td {
		opacity: 0.55;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr);
		gap: 1rem;
	}
	@container ptres (max-width: 800px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
		.hero {
			grid-template-columns: auto minmax(0, 1fr);
		}
		.top {
			grid-column: 1 / -1;
			justify-items: start;
		}
	}
	.cols .panel {
		overflow-x: auto;
	}
	/* A phone keeps rank, name and the number that decides it; the detail is on a wider screen. */
	@container ptres (max-width: 600px) {
		.x {
			display: none;
		}
		.who {
			max-width: 11rem;
		}
		td small {
			display: block;
		}
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.muted {
		color: var(--text-3);
		font-weight: 600;
	}
	.small {
		font-size: 0.84rem;
	}
</style>
