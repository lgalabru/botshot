<script lang="ts">
	// The organizer's panel: this round's lottery (who was drawn, their shortlists, their choices
	// and how close the room is to each), the ledger checks, the simulated crowd and its
	// characters, the fair values, where the crowd joins from, and the organizer's actions: a
	// ruling, ending the round, forfeiting a trader's round and disqualifying a reader.
	import type { GameAction, Json } from '../../api/types.ts';
	import ConfirmButton from '../../components/ConfirmButton.svelte';
	import { countdownText } from '../../show/format.ts';
	import type { PtAdmin, PtPublic } from './types.ts';
	import { credits, price, prob, secs, SHORT, tickerOf } from './view.ts';

	let {
		admin,
		pub,
		act,
		enabled,
		seatName,
		now
	}: {
		admin: PtAdmin;
		pub: PtPublic;
		act: (action: GameAction) => Promise<Json>;
		enabled: boolean;
		seatName: (id: string | null) => string;
		now: number;
	} = $props();

	const uid = $props.id();
	let ruling = $state('');
	let rulingSeat = $state('');
	let dqSeat = $state('');
	let dqReason = $state('');
	let ffTrader = $state('');
	let ffReason = $state('');
	let done = $state<string | null>(null);

	const trading = $derived(pub.clock.phase === 'trading');
	const live = $derived(pub.seats.filter((s) => s.status !== 'out'));

	async function send(action: GameAction, ok: string) {
		done = null;
		const r = await act(action);
		if (r != null) done = ok;
	}
</script>

<section class="admin" aria-label="Organizer">
	<header>
		<h3>Organizer</h3>
		<span class="tiny muted num">show clock {countdownText(now)} · round {pub.round} of {pub.rounds}</span>
	</header>

	<div class="cols">
		<div class="block wide">
			<h4>The lottery · round {admin.lottery.round} <span class="tiny muted">hidden from everyone else until the reveal</span></h4>
			<p class="tiny muted num">{admin.lottery.eligible} eligible ({admin.lottery.real_eligible} people) · seed <code>{admin.lottery.seed}</code></p>
			{#if admin.lottery.insiders.length}
				<table>
					<thead><tr><th>Slot</th><th>Trader</th><th>Who</th><th>Shortlist</th><th>Choice</th><th class="r">Room on it</th></tr></thead>
					<tbody>
						{#each admin.lottery.insiders as i (i.slot)}
							<tr class={{ hot: i.pooled >= pub.threshold }}>
								<td class="num">{i.slot}</td>
								<td class="num"><b>{i.trader}</b></td>
								<td>{i.spectator_id ? 'person' : `simulated, ${i.style ?? ''}`}</td>
								<td>{tickerOf(pub, i.shortlist[0])} / {tickerOf(pub, i.shortlist[1])}</td>
								<td>{i.choice ? `${tickerOf(pub, i.choice.company)} · ${SHORT[i.choice.event]} (${i.choice.by})` : 'not yet'}</td>
								<td class="r num">{i.choice ? `${prob(i.pooled)}${i.over_ms ? ` · over ${secs(i.over_ms)}` : ''}` : '–'}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			{:else}
				<p class="small muted">No insiders drawn this round.</p>
			{/if}
		</div>

		<div class="block">
			<h4>Ledger</h4>
			<dl class="num">
				<div><dt>Checks</dt><dd class={admin.ledger.ok ? 'good' : 'bad'}>{admin.ledger.ok ? 'every step balances' : 'a check failed'}</dd></div>
				<div><dt>Cash sum</dt><dd>{credits(admin.ledger.cash_sum)}</dd></div>
				<div><dt>Net positions</dt><dd>{admin.ledger.positions_net.join(' · ')}</dd></div>
				<div><dt>Pot · fees</dt><dd>{credits(admin.ledger.pot)} · {credits(admin.ledger.fees)}</dd></div>
				<div><dt>Origins</dt><dd>{admin.origins.distinct} distinct · at most {admin.origins.max_accounts} accounts on one</dd></div>
			</dl>
		</div>

		<div class="block">
			<h4>Simulated crowd · {admin.backfill.active} active</h4>
			<dl class="num">
				{#each Object.entries(admin.backfill.by_character) as [k, v] (k)}
					<div><dt>{k}</dt><dd>{v}</dd></div>
				{/each}
			</dl>
			<h4>Fair values</h4>
			<p class="small num">
				{#each admin.fair as f, c (c)}<span class="fair">{tickerOf(pub, c)} {price(f)}</span>{/each}
			</p>
		</div>
	</div>

	<div class="actions">
		<div class="act">
			<label for="{uid}-ruling">Ruling</label>
			<input id="{uid}-ruling" type="text" maxlength="500" placeholder="What the organizer decided, in a sentence" bind:value={ruling} disabled={!enabled} />
			<select bind:value={rulingSeat} disabled={!enabled} aria-label="About reader">
				<option value="">No reader</option>
				{#each pub.seats as s (s.seat_id)}<option value={s.seat_id}>{s.name}</option>{/each}
			</select>
			<button class="small" disabled={!enabled || !ruling.trim()} onclick={() => send({ type: 'ruling', text: ruling.trim(), ...(rulingSeat ? { seat_id: rulingSeat } : {}) }, 'Ruling posted.')}>Post</button>
		</div>
		<div class="act">
			<span class="lbl">Round</span>
			<ConfirmButton question="End round {pub.round}'s trading after this step? The reveal follows at once." confirmLabel="End trading" disabled={!enabled || !trading} small onconfirm={() => send({ type: 'end_round' }, `Round ${pub.round} ends after this step.`)}>End trading now</ConfirmButton>
		</div>
		<div class="act">
			<label for="{uid}-ff">Forfeit</label>
			<input id="{uid}-ff" type="text" placeholder="Trader code, #0412" bind:value={ffTrader} disabled={!enabled} />
			<input type="text" placeholder="Reason" bind:value={ffReason} disabled={!enabled} aria-label="Forfeit reason" />
			<ConfirmButton question="Forfeit {ffTrader}'s profit this round, as a bust's?" confirmLabel="Forfeit" disabled={!enabled || !trading || !ffTrader.trim() || !ffReason.trim()} small onconfirm={() => send({ type: 'forfeit', trader: ffTrader.trim(), reason: ffReason.trim() }, `${ffTrader.trim()} forfeits this round.`)}>Forfeit</ConfirmButton>
		</div>
		<div class="act">
			<label for="{uid}-dq">Disqualify</label>
			<select id="{uid}-dq" bind:value={dqSeat} disabled={!enabled}>
				<option value="">Pick a reader</option>
				{#each live as s (s.seat_id)}<option value={s.seat_id}>{s.name}</option>{/each}
			</select>
			<input type="text" placeholder="Reason" bind:value={dqReason} disabled={!enabled} aria-label="Disqualify reason" />
			<ConfirmButton question="Disqualify {seatName(dqSeat)}? It leaves the pool and ranks last." confirmLabel="Disqualify" disabled={!enabled || !dqSeat || !dqReason.trim()} small onconfirm={() => send({ type: 'disqualify', seat_id: dqSeat, reason: dqReason.trim() }, `${seatName(dqSeat)} is disqualified.`)}>Disqualify</ConfirmButton>
		</div>
		{#if done}<p class="small good" role="status">{done}</p>{/if}
	</div>
</section>

<style>
	.admin {
		display: grid;
		gap: 0.8rem;
		container: ptadmin / inline-size;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	h3 {
		margin: 0;
		font-size: 1rem;
	}
	h4:first-child {
		margin-top: 0;
	}
	h4 {
		margin: 0.6rem 0 0.3rem;
		font-size: 0.86rem;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 2fr) minmax(0, 1fr) minmax(0, 1fr);
		gap: 1rem;
	}
	@container ptadmin (max-width: 900px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.block {
		min-width: 0;
		overflow-x: auto;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.82rem;
	}
	th,
	td {
		padding: 0.25rem 0.4rem;
		text-align: left;
		border-bottom: 1px solid var(--border);
		vertical-align: top;
	}
	/* Codes and numbers stay whole; the words may wrap so the last column is never cut. */
	td:first-child,
	td:nth-child(2),
	th {
		white-space: nowrap;
	}
	.r {
		text-align: right;
	}
	tr.hot td {
		color: #ff9a94;
	}
	dl {
		margin: 0;
		display: grid;
		gap: 0.25rem;
		font-size: 0.82rem;
	}
	dl div {
		display: flex;
		justify-content: space-between;
		gap: 0.6rem;
	}
	dt {
		color: var(--text-3);
	}
	dd {
		margin: 0;
		text-align: right;
	}
	.fair {
		display: inline-block;
		margin-right: 0.6rem;
	}
	.actions {
		display: grid;
		gap: 0.5rem;
	}
	.act {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem;
	}
	.act label,
	.act .lbl {
		min-width: 6rem;
		font-weight: 700;
		font-size: 0.86rem;
	}
	.act input[type='text'] {
		flex: 1 1 10rem;
		min-width: 0;
	}
	.good {
		color: var(--good);
	}
	.bad {
		color: var(--bad);
	}
	.muted {
		color: var(--text-3);
	}
	.tiny {
		font-size: 0.72rem;
	}
</style>
