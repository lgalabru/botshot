<script lang="ts">
	// The organizer's panel: the hidden market schedule, the ledger checks (exchange cash, net
	// position, the crowd's chips), each seat's model timing, and the organizer's actions: a
	// ruling, ending the ring now, dropping a seat a rung and disqualifying a seat.
	import type { GameAction, Json } from '../../api/types.ts';
	import ConfirmButton from '../../components/ConfirmButton.svelte';
	import { countdownText } from '../../show/format.ts';
	import { seatColor } from '../../show/seats.ts';
	import type { SqAdmin, SqPublic, SqSettings } from './types.ts';
	import { chips, credits, scheduleInMs, scheduleWords } from './view.ts';

	let {
		admin,
		pub,
		settings,
		act,
		enabled,
		seatName,
		now
	}: {
		admin: SqAdmin;
		pub: SqPublic;
		settings: SqSettings;
		act: (action: GameAction) => Promise<Json>;
		/** False during a replay or outside a running stage. */
		enabled: boolean;
		seatName: (id: string | null) => string;
		now: number;
	} = $props();

	const uid = $props.id();
	let ruling = $state('');
	let rulingSeat = $state('');
	let dqSeat = $state('');
	let dqReason = $state('');
	let dropSeat = $state('');
	let done = $state<string | null>(null);

	const live = $derived(pub.seats.filter((s) => s.zone !== 'out' && s.zone !== 'winner'));
	const inRing = $derived(pub.clock.phase === 'ring');
	const timing = $derived(
		pub.seats.map((s) => ({ s, t: admin.timing[s.seat_id] ?? { calls: 0, max_micros: 0, mean_micros: 0 } })).sort((a, b) => b.t.max_micros - a.t.max_micros)
	);
	const deadlineUs = $derived(settings.deadline_ms * 1000);

	async function send(action: GameAction, ok: string) {
		done = null;
		const r = await act(action);
		if (r != null) done = ok;
	}
</script>

<section class="admin" aria-label="Organizer">
	<header>
		<h3>Organizer</h3>
		<span class="tiny muted">show clock {countdownText(now)}</span>
	</header>

	<div class="cols">
		<div class="block">
			<h4>Hidden schedule <span class="tiny muted">next market structures; players never see this</span></h4>
			{#if admin.schedule.length}
				<table>
					<thead><tr><th>Step</th><th class="r">In</th><th>What</th></tr></thead>
					<tbody>
						{#each admin.schedule.slice(0, 12) as item (`${item.step}-${item.kind}`)}
							{@const inMs = scheduleInMs(pub, settings, item.step)}
							<tr class={item.kind}>
								<td class="num">{item.step}</td>
								<td class="r num">{inMs == null ? 'now' : countdownText(inMs)}</td>
								<td>{scheduleWords(item)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			{:else}
				<p class="small muted">Nothing left on the schedule.</p>
			{/if}
		</div>

		<div class="block">
			<h4>Ledger checks</h4>
			<ul class="checks">
				<li class={admin.ledger.ok ? 'ok' : 'bad'}>
					<b>{admin.ledger.ok ? 'Exchange balances' : 'Exchange out of balance'}</b>
					<span class="num">cash sum {admin.ledger.cash_sum.toFixed(2)} · net position {admin.ledger.positions_net} · fees {credits(admin.ledger.fees)} · idle fees {credits(admin.ledger.idle)}</span>
				</li>
				<li class={admin.crowd_ledger.ok ? 'ok' : 'bad'}>
					<b>{admin.crowd_ledger.ok ? 'Crowd chips add up' : 'Crowd chips do not add up'}</b>
					<span class="num">balances {chips(admin.crowd_ledger.balances)} + pools {chips(admin.crowd_ledger.pools)} + house {chips(admin.crowd_ledger.house)} = {chips(admin.crowd_ledger.total)}</span>
				</li>
			</ul>
			<h4>Model timing <span class="tiny muted">deadline {settings.deadline_ms} ms</span></h4>
			<table>
				<thead><tr><th>Seat</th><th class="r">Calls</th><th class="r">Mean</th><th class="r">Slowest</th></tr></thead>
				<tbody>
					{#each timing as { s, t } (s.seat_id)}
						<tr style:--c={seatColor(s.seat_id)} class={{ out: s.zone === 'out' }}>
							<td class="nm">{s.name}</td>
							<td class="r num">{t.calls.toLocaleString('en-US')}</td>
							<td class="r num">{t.mean_micros} µs</td>
							<td class={['r', 'num', { slow: t.max_micros > deadlineUs / 2 }]}>{t.max_micros} µs</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</div>

	<div class="block actions">
		<h4>Actions</h4>
		<div class="row">
			<label for="{uid}-drop">Drop a seat a rung</label>
			<select id="{uid}-drop" bind:value={dropSeat} disabled={!enabled}>
				<option value="">Choose a seat…</option>
				{#each live as s (s.seat_id)}<option value={s.seat_id} disabled={s.dropped != null}>{s.name}{s.dropped ? ' (dropped)' : ''}</option>{/each}
			</select>
			<button class="small" disabled={!enabled || !dropSeat || !pub.drop.open} onclick={() => send({ type: 'drop', seat_id: dropSeat }, `${seatName(dropSeat)} drops from the next step.`)}>Drop it</button>
			{#if !pub.drop.open}<span class="tiny muted">the drop window is closed</span>{/if}
		</div>
		<div class="row">
			<ConfirmButton question="End ring {pub.ring} after this step? The cut happens at once." confirmLabel="End the ring" disabled={!enabled || !inRing} small onconfirm={() => send({ type: 'end_ring' }, `Ring ${pub.ring} ends after this step.`)}>End the ring now</ConfirmButton>
			<span class="tiny muted">The cut runs on the scores as they stand.</span>
		</div>
		<div class="row">
			<label for="{uid}-ruling">Ruling</label>
			<input id="{uid}-ruling" type="text" maxlength="280" placeholder="What the organizer decided, in a sentence" bind:value={ruling} disabled={!enabled} />
			<select bind:value={rulingSeat} disabled={!enabled} aria-label="About seat">
				<option value="">No seat</option>
				{#each pub.seats as s (s.seat_id)}<option value={s.seat_id}>{s.name}</option>{/each}
			</select>
			<button class="small" disabled={!enabled || !ruling.trim()} onclick={() => send(rulingSeat ? { type: 'ruling', text: ruling.trim(), seat_id: rulingSeat } : { type: 'ruling', text: ruling.trim() }, 'Ruling posted.')}>Post</button>
		</div>
		<div class="row">
			<label for="{uid}-dq">Disqualify</label>
			<select id="{uid}-dq" bind:value={dqSeat} disabled={!enabled}>
				<option value="">Choose a seat…</option>
				{#each live as s (s.seat_id)}<option value={s.seat_id}>{s.name}</option>{/each}
			</select>
			<input type="text" placeholder="Reason" bind:value={dqReason} disabled={!enabled} aria-label="Reason" />
			<ConfirmButton question="Disqualify {seatName(dqSeat)}? Its position is closed and it ranks last; stakes on it are refunded." confirmLabel="Disqualify" disabled={!enabled || !dqSeat || !dqReason.trim()} small onconfirm={() => send({ type: 'disqualify', seat_id: dqSeat, reason: dqReason.trim() }, `${seatName(dqSeat)} is disqualified.`)}>Disqualify</ConfirmButton>
		</div>
		{#if done}<p class="done" role="status">{done}</p>{/if}
	</div>
</section>

<style>
	.admin {
		display: grid;
		gap: 0.8rem;
	}
	header {
		display: flex;
		align-items: baseline;
		gap: 0.8rem;
	}
	h3,
	h4 {
		margin: 0;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 1rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.55rem;
		padding: 0.8rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.86rem;
	}
	th {
		font-size: 0.68rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
		text-align: left;
		padding: 0.15rem 0.35rem;
	}
	td {
		padding: 0.18rem 0.35rem;
		border-top: 1px solid var(--border);
	}
	.r {
		text-align: right;
	}
	tr.echo td:last-child {
		color: #c48cff;
	}
	tr.whisper td:last-child {
		color: #45d0c0;
	}
	tr.drift td:last-child {
		color: #6aa9ff;
	}
	.nm {
		border-left: 3px solid var(--c);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		max-width: 14rem;
	}
	tr.out td {
		color: var(--text-3);
	}
	.slow {
		color: var(--warn);
	}
	.checks {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
	}
	.checks li {
		display: grid;
		padding: 0.35rem 0.55rem;
		border-radius: var(--radius-sm);
		font-size: 0.86rem;
	}
	.checks li.ok {
		background: var(--good-bg);
	}
	.checks li.ok b {
		color: var(--good);
	}
	.checks li.bad {
		background: var(--bad-bg);
	}
	.checks li.bad b {
		color: var(--bad);
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.45rem;
	}
	.row label {
		min-width: 9rem;
		font-weight: 650;
	}
	.row input[type='text'] {
		flex: 1 1 14rem;
		min-width: 10rem;
	}
	.done {
		margin: 0;
		color: var(--good);
	}
	@media (max-width: 900px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
