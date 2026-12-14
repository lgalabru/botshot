<script lang="ts">
	// The organizer's panel: the hidden jump schedule and the decoy herds, the tip out now with its
	// direction and who holds it, the next lottery's pool, the backfill, the ledger checks, each
	// maker's model timing, and the organizer's actions: a ruling, disqualifying a maker, kicking
	// a spectator.
	import type { GameAction, Json } from '../../api/types.ts';
	import ConfirmButton from '../../components/ConfirmButton.svelte';
	import { countdownText, showClock } from '../../show/format.ts';
	import { seatColor } from '../../show/seats.ts';
	import type { PoAdmin, PoPublic, PoSettings } from './types.ts';
	import { credits, scheduleRows, signedCredits, signedPct } from './view.ts';

	let {
		admin,
		pub,
		settings,
		act,
		enabled,
		seatName,
		now
	}: {
		admin: PoAdmin;
		pub: PoPublic;
		settings: PoSettings;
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
	let kickId = $state('');
	let kickReason = $state('');
	let done = $state<string | null>(null);

	const jumps = $derived(scheduleRows(admin, pub.step, settings));
	const herds = $derived(admin.schedule.herds.map((h) => ({ ...h, at: h.step * settings.step_ms, end: (h.step + h.steps) * settings.step_ms })));
	const live = $derived(pub.seats.filter((s) => s.status === 'in'));
	const timing = $derived(pub.seats.map((s) => ({ s, t: admin.timing[s.seat_id] ?? { calls: 0, max_micros: 0, mean_micros: 0 } })));
	const deadlineUs = $derived(settings.deadline_ms * 1000);
	const people = $derived(admin.tip?.drawn.filter((a) => !/^bf\d+$/.test(a)) ?? []);

	async function send(action: GameAction, ok: string) {
		done = null;
		const r = await act(action);
		if (r != null) done = ok;
	}
</script>

<section class="admin" aria-label="Organizer">
	<header>
		<h3>Organizer</h3>
		<span class="tiny muted">show clock {showClock(now)} · step {pub.step}</span>
	</header>

	<div class="cols">
		<div class="block">
			<h4>Jump schedule <span class="tiny muted">secret; committed before step 1</span></h4>
			{#if admin.tip}
				<p class={['tipnow', admin.tip.direction]}>
					<b>Tip {admin.tip.id} is out: {admin.tip.direction}.</b>
					{admin.tip.drawn.length} of {admin.tip.pool} drawn: <span class="num">{admin.tip.drawn.join(', ')}</span>
				</p>
			{:else}
				<p class="small muted">No tip out. The next lottery would draw from {admin.next_pool} accounts.</p>
			{/if}
			<table>
				<thead><tr><th>Jump</th><th class="r">At</th><th class="r">Tip at</th><th class="r">Size</th><th class="r">In</th></tr></thead>
				<tbody>
					{#each jumps as j (j.id)}
						<tr class={j.state}>
							<td>#{j.id}{#if j.state === 'tipped'} <span class="tag warn">tipped</span>{:else if j.state === 'next'} <span class="tag">next</span>{/if}</td>
							<td class="r num">{showClock(j.at_ms)}</td>
							<td class="r num">{showClock(j.tip_at_ms)}</td>
							<td class={['r', 'num', j.pct >= 0 ? 'up' : 'down']}>{signedPct(j.pct)}</td>
							<td class="r num">{j.state === 'done' ? 'done' : countdownText(j.at_ms - now)}</td>
						</tr>
					{/each}
				</tbody>
			</table>
			<h4>Decoy herds <span class="tiny muted">one-sided noise, no jump</span></h4>
			<p class="herds num">
				{#each herds as h, i (i)}
					<span class={['herd', { done: h.end <= now, on: h.at <= now && h.end > now }]}>{showClock(h.at)} {h.side}</span>
				{:else}
					<span class="muted">none</span>
				{/each}
			</p>
		</div>

		<div class="block">
			<h4>Ledger checks</h4>
			<ul class="checks">
				<li class={admin.ledger.ok ? 'ok' : 'bad'}>
					<b>{admin.ledger.ok ? 'Every check has held' : 'A check failed'}</b>
					<span class="num">cash sum {admin.ledger.cash_sum} · net position {admin.ledger.positions_net} · zero-sum {admin.ledger.zero_sum}</span>
				</li>
			</ul>
			<h4>Backfill</h4>
			<p class="small num">{admin.backfill.on} trading of {settings.backfill_target} · {admin.backfill.tipped} tipped now · extracted {signedCredits(admin.backfill.extracted)}</p>
			<h4>Model timing <span class="tiny muted">deadline {settings.deadline_ms} ms a call</span></h4>
			<table>
				<thead><tr><th>Maker</th><th class="r">Calls</th><th class="r">Mean</th><th class="r">Slowest</th><th class="r">Faults</th></tr></thead>
				<tbody>
					{#each timing as { s, t } (s.seat_id)}
						<tr style:--c={seatColor(s.seat_id)} class={{ out: s.status === 'out' }}>
							<td class="nm">{s.name}</td>
							<td class="r num">{t.calls.toLocaleString('en-US')}</td>
							<td class="r num">{t.mean_micros} µs</td>
							<td class={['r', 'num', { slow: t.max_micros > deadlineUs / 2 }]}>{t.max_micros} µs</td>
							<td class="r num">{s.faults.late + s.faults.invalid + s.faults.failed}{s.dark ? ' · dark' : ''}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</div>

	<div class="block actions">
		<h4>Actions</h4>
		<div class="row">
			<label for="{uid}-ruling">Ruling</label>
			<input id="{uid}-ruling" type="text" maxlength="280" placeholder="What the organizer decided, in a sentence" bind:value={ruling} disabled={!enabled} />
			<select bind:value={rulingSeat} disabled={!enabled} aria-label="About maker">
				<option value="">No maker</option>
				{#each pub.seats as s (s.seat_id)}<option value={s.seat_id}>{s.name}</option>{/each}
			</select>
			<button class="small" disabled={!enabled || !ruling.trim()} onclick={() => send(rulingSeat ? { type: 'ruling', text: ruling.trim(), seat_id: rulingSeat } : { type: 'ruling', text: ruling.trim() }, 'Ruling posted.')}>Post</button>
		</div>
		<div class="row">
			<label for="{uid}-dq">Disqualify a maker</label>
			<select id="{uid}-dq" bind:value={dqSeat} disabled={!enabled}>
				<option value="">Choose a maker…</option>
				{#each live as s (s.seat_id)}<option value={s.seat_id}>{s.name}</option>{/each}
			</select>
			<input type="text" placeholder="Reason" bind:value={dqReason} disabled={!enabled} aria-label="Reason" />
			<ConfirmButton question="Disqualify {seatName(dqSeat)}? Its quotes are cancelled, its position frozen, and it ranks last." confirmLabel="Disqualify" disabled={!enabled || !dqSeat || !dqReason.trim()} small onconfirm={() => send({ type: 'disqualify', seat_id: dqSeat, reason: dqReason.trim() }, `${seatName(dqSeat)} is disqualified.`)}>Disqualify</ConfirmButton>
		</div>
		<div class="row">
			<label for="{uid}-kick">Kick a spectator</label>
			<input id="{uid}-kick" type="text" list="{uid}-ids" placeholder="Spectator id, like c12" bind:value={kickId} disabled={!enabled} class="short" />
			<datalist id="{uid}-ids">{#each people as id (id)}<option value={id}></option>{/each}</datalist>
			<input type="text" placeholder="Reason" bind:value={kickReason} disabled={!enabled} aria-label="Reason" />
			<ConfirmButton question="Kick {kickId}? They can no longer trade and are not ranked." confirmLabel="Kick" disabled={!enabled || !kickId.trim() || !kickReason.trim()} small onconfirm={() => send({ type: 'kick', spectator_id: kickId.trim(), reason: kickReason.trim() }, `${kickId.trim()} is kicked.`)}>Kick</ConfirmButton>
		</div>
		{#if admin.kicked.length}<p class="tiny muted">Kicked: {admin.kicked.join(', ')}</p>{/if}
		{#if done}<p class="note" role="status">{done}</p>{/if}
		<p class="tiny muted">The flow bonus pays {credits(settings.flow_pool)} a {settings.bonus_window_s} s window; each taker counts at most {settings.count_cap} lots a maker.</p>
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
	tr.done td {
		color: var(--text-3);
	}
	tr.tipped td {
		background: color-mix(in srgb, var(--tip) 14%, transparent);
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	tr.done .up,
	tr.done .down {
		opacity: 0.6;
	}
	.tipnow {
		margin: 0;
		padding: 0.4rem 0.6rem;
		border-radius: var(--radius-sm);
		border-left: 4px solid var(--tip);
		background: color-mix(in srgb, var(--tip) 12%, transparent);
		font-size: 0.86rem;
		overflow-wrap: anywhere;
	}
	.tipnow.up b {
		color: var(--up);
	}
	.tipnow.down b {
		color: var(--down);
	}
	.herds {
		margin: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem;
		font-size: 0.8rem;
	}
	.herd {
		padding: 0.05rem 0.4rem;
		border-radius: 99px;
		border: 1px solid var(--border);
	}
	.herd.done {
		color: var(--text-3);
	}
	.herd.on {
		border-color: var(--tip);
		color: var(--tip);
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
		min-width: 9.5rem;
		font-weight: 650;
	}
	.row input[type='text'] {
		flex: 1 1 14rem;
		min-width: 10rem;
	}
	.row input.short {
		flex: 0 1 11rem;
	}
	.note {
		margin: 0;
		color: var(--good);
	}
	@media (max-width: 900px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
