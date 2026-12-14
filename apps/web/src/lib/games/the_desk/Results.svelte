<script lang="ts">
	// The Desk's results: the champion, the bracket in full, the standings, then each table in
	// turn: desks in finishing order with what made their worth (trading, wages, fees), how they
	// were run (orders, recalls, time at the console, house calls) and which roles paid.
	import { describeFailure } from '../../api/client.ts';
	import Empty from '../../components/Empty.svelte';
	import Icon from '../../components/Icon.svelte';
	import { shortHash, timeOfDay } from '../../format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import SeatBadge from '../../show/SeatBadge.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { ResultsProps } from '../types.ts';
	import Bracket from './Bracket.svelte';
	import { bracket, champion, credits, deskColor, readDetail, readSettings, readSummary, ROLE_WORDS, ROLES, secs, signedCredits } from './view.ts';

	let { match, mySeatId = null, download = null }: ResultsProps = $props();

	const results = $derived((match.module_results ?? []).map((r) => ({ r, s: readSummary(r.summary) })));
	const played = $derived(results.filter((x) => !x.r.voided));
	const start = $derived(readSettings(match.settings).start_treasury);
	const stages = $derived(bracket(match, null));
	const champ = $derived(champion(match));
	const name = (id: string | null) => (id ? (match.seats.find((s) => s.id === id)?.name ?? id) : '—');
	const finished = $derived(match.phase === 'finished');
	const last = $derived(results.at(-1)?.r ?? null);
	const worthIn = (seatId: string, stage: number) => results.find((x) => x.r.stage === stage)?.r.rows.find((row) => row.seat_id === seatId)?.score ?? null;
	let downloadError = $state<string | null>(null);
</script>

{#if !results.length}
	<Empty title="No result yet">Each table's result appears here at its bell.</Empty>
{:else}
	<div class="stack desk-results">
		{#if champ && finished}
			<section class="card crown" style:--c={champ.seat_id ? seatColor(champ.seat_id) : 'var(--gold)'}>
				{#if champ.seat_id}<SeatAvatar seatId={champ.seat_id} size={64} ring />{/if}
				<div class="words">
					<div class="kicker">Champion · richest desk in the final</div>
					<div class="name">{champ.seat_id ? name(champ.seat_id) : champ.name}</div>
					<div class="small muted">{credits(champ.worth)} at the bell · {signedCredits(champ.worth - start)} on the {credits(start)} it started with</div>
				</div>
			</section>
		{/if}

		<section class="card">
			<h3>The bracket</h3>
			<Bracket {stages} {mySeatId} />
		</section>

		<section class="card">
			<div class="spread">
				<h3>Standings</h3>
				<span class="row">
					{#if last}<span class="tiny muted">last table ended {timeOfDay(last.ended_at)} · record #{last.record_head.seq} <code>{shortHash(last.record_head.hash, 10)}</code></span>{/if}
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
							{#each played as x (x.r.stage)}<th class="r">{x.r.label}</th>{/each}
							<th class="r">Last worth</th>
						</tr>
					</thead>
					<tbody>
						{#each match.standings as st (st.seat_id)}
							<tr class={{ me: st.seat_id === mySeatId, first: st.rank === 1 }}>
								<td class="num">{st.rank ?? '—'}</td>
								<td><SeatBadge seatId={st.seat_id} name={name(st.seat_id)} out={st.eliminated} you={st.seat_id === mySeatId} /></td>
								{#each played as x (x.r.stage)}
									{@const w = worthIn(st.seat_id, x.r.stage)}
									<td class="r num">{w == null ? '—' : credits(w)}</td>
								{/each}
								<td class="r num strong">{credits(st.points)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			<p class="tiny muted">The final's places first, then semi-final thirds by worth, then fourths.</p>
		</section>

		{#each results as x (x.r.stage)}
			<section class="card">
				<div class="spread">
					<h3>{x.r.label}{#if x.r.voided} <span class="tag warn">voided</span>{/if}</h3>
					<span class="tiny muted">{x.s.changes} scheduled changes · {x.s.house_calls} house calls · ${x.s.cost_usd.toFixed(3)}</span>
				</div>
				<div class="table-wrap">
					<table>
						<thead>
							<tr>
								<th>#</th>
								<th>Desk</th>
								<th class="r">Worth</th>
								<th class="r">Trading</th>
								<th class="r">Wages</th>
								<th class="r">Fees</th>
								<th class="r" title="Hires · recalls · moves">Orders</th>
								<th class="r" title="Agents blown out · walked out">Lost</th>
								<th class="r" title="Time a person ran the desk">Console</th>
								<th class="r" title="House calls · late · invalid">Calls</th>
								<th>Result</th>
							</tr>
						</thead>
						<tbody>
							{#each x.s.ranks as rank, i (rank.desk)}
								{@const row = rank.seat_id ? x.r.rows.find((r) => r.seat_id === rank.seat_id) : null}
								{@const d = row ? readDetail(row.detail) : null}
								<tr class={{ me: rank.seat_id === mySeatId, first: i === 0 }}>
									<td class="num">{i + 1}</td>
									<td>
										<span class="desk"><span class="letter" style:--c={deskColor(rank.desk)}>{rank.desk}</span>{#if rank.seat_id}<SeatBadge seatId={rank.seat_id} name={name(rank.seat_id)} />{:else}<span class="muted">{rank.name} · house</span>{/if}</span>
									</td>
									<td class="r num strong">{credits(rank.worth)}</td>
									{#if d}
										<td class={['r', 'num', d.trading_pnl >= 0 ? 'up' : 'down']}>{signedCredits(d.trading_pnl)}</td>
										<td class="r num">−{credits(d.wages)}</td>
										<td class="r num">−{credits(d.fees)}</td>
										<td class="r num">{d.hires} · {d.recalls} · {d.moves}</td>
										<td class="r num">{d.blown_out} · {d.walkouts}</td>
										<td class="r num">{d.console_ms ? secs(d.console_ms) : '—'}</td>
										<td class="r num">{d.house_calls} · {d.late} · {d.invalid}</td>
									{:else}
										<td colspan="7" class="muted small">A house filler: not ranked in the match</td>
									{/if}
									<td>{#if row}<span class={['verdict', { through: rank.seat_id != null && x.s.advance.includes(rank.seat_id), out: row.eliminated }]}>{row.headline}</span>{/if}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
				<ul class="byrole">
					{#each ROLES as r (r)}
						{@const b = x.s.by_role[r]}
						<li><b>{ROLE_WORDS[r]}</b> {b.agents} hired · trading <span class={b.pnl >= 0 ? 'up' : 'down'}>{signedCredits(b.pnl)}</span> · wages −{credits(b.wages)}</li>
					{/each}
				</ul>
			</section>
		{/each}
	</div>
{/if}

<style>
	.desk-results {
		--desk-accent: #3fa7d6;
		/* One column no wider than the page: the wide tables scroll inside their cards instead of
		   pushing the champion and the bracket off a phone's screen. */
		grid-template-columns: minmax(0, 1fr);
	}
	.desk-results > :global(*) {
		min-width: 0;
	}
	.crown .words {
		min-width: 0;
	}
	.crown {
		display: flex;
		align-items: center;
		gap: 1.1rem;
		border-left: 6px solid var(--gold);
		background: linear-gradient(90deg, color-mix(in srgb, var(--gold) 14%, var(--surface)), var(--surface) 60%);
	}
	.kicker {
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--gold);
	}
	.crown .name {
		font-family: var(--display);
		font-size: 1.9rem;
		font-weight: 900;
	}
	h3 {
		margin: 0 0 0.5rem;
	}
	.r {
		text-align: right;
	}
	.strong {
		font-weight: 800;
	}
	tr.first td {
		background: color-mix(in srgb, var(--gold) 8%, transparent);
	}
	tr.me td {
		background: color-mix(in srgb, var(--accent) 10%, transparent);
	}
	.desk {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
	}
	.letter {
		display: inline-grid;
		place-items: center;
		width: 1.3rem;
		height: 1.3rem;
		border-radius: 4px;
		background: var(--c);
		color: #0b0e13;
		font-size: 0.72rem;
		font-weight: 900;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.verdict {
		font-size: 0.78rem;
		font-weight: 800;
		white-space: nowrap;
	}
	.verdict.through {
		color: var(--up);
	}
	.verdict.out {
		color: var(--down);
	}
	.byrole {
		list-style: none;
		margin: 0.6rem 0 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem 1.2rem;
		font-size: 0.82rem;
		color: var(--text-2);
	}
	.num {
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.desk-results :global(.bracket) {
		--stage-panel: var(--surface-2);
	}
</style>
