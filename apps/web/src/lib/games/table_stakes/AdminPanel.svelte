<script lang="ts">
	// The organizer's panel: the deal and its commitment, both chip checks, each seat's usage, the
	// last raw answer per seat, and the organizer's actions: a ruling, voiding the hand,
	// disqualifying a seat and setting the blind level.
	import type { GameAction, Json } from '../../api/types.ts';
	import ConfirmButton from '../../components/ConfirmButton.svelte';
	import { shortHash } from '../../format.ts';
	import { seatColor } from '../../show/seats.ts';
	import type { TsAdmin, TsPublic, TsSettings } from './types.ts';
	import { chips } from './view.ts';

	let {
		admin,
		pub,
		settings,
		act,
		enabled,
		seatName
	}: {
		admin: TsAdmin;
		pub: TsPublic;
		settings: TsSettings;
		act: (action: GameAction) => Promise<Json>;
		/** False during a replay or outside a running stage. */
		enabled: boolean;
		seatName: (id: string | null) => string;
	} = $props();

	const uid = $props.id();
	let ruling = $state('');
	let rulingSeat = $state('');
	let dqSeat = $state('');
	let dqReason = $state('');
	let level = $state(1);
	let answerSeat = $state('');
	let done = $state<string | null>(null);

	const inSeats = $derived(pub.seats.filter((s) => s.status === 'in'));
	const answerFor = $derived(answerSeat || pub.seats[0]?.seat_id || '');
	const answer = $derived(admin.answers[answerFor] ?? null);
	const phase = $derived(pub.clock.phase);

	async function send(action: GameAction, ok: string) {
		done = null;
		const r = await act(action);
		if (r != null) done = ok;
	}
</script>

<section class="admin" aria-label="Organizer">
	<h3>Organizer</h3>
	{#if done}<p class="done" role="status">{done}</p>{/if}

	<div class="actions">
		<form
			class="act"
			onsubmit={(e) => {
				e.preventDefault();
				if (ruling.trim()) send({ type: 'ruling', text: ruling.trim(), ...(rulingSeat ? { seat_id: rulingSeat } : {}) }, 'Ruling announced.').then(() => (ruling = ''));
			}}
		>
			<label for="{uid}-ruling">Ruling</label>
			<input id="{uid}-ruling" bind:value={ruling} placeholder="Announced to the table" maxlength="280" disabled={!enabled} />
			<select bind:value={rulingSeat} disabled={!enabled} aria-label="About a seat (optional)">
				<option value="">No seat</option>
				{#each pub.seats as s (s.seat_id)}<option value={s.seat_id}>{s.name}</option>{/each}
			</select>
			<button class="primary" disabled={!enabled || !ruling.trim()}>Announce</button>
		</form>

		<div class="act">
			<span class="lbl">This hand</span>
			<ConfirmButton question="Void hand {pub.hand}? Orders are cancelled, the cards opened for the record, nothing settles and fees are waived." confirmLabel="Void the hand" onconfirm={() => send({ type: 'void_hand' }, `Hand ${pub.hand} voided.`)} disabled={!enabled || phase === 'break'}>
				Void hand {pub.hand}
			</ConfirmButton>
		</div>

		<div class="act">
			<label for="{uid}-dq">Disqualify</label>
			<select id="{uid}-dq" bind:value={dqSeat} disabled={!enabled}>
				<option value="">Pick a seat</option>
				{#each inSeats as s (s.seat_id)}<option value={s.seat_id}>{s.name}</option>{/each}
			</select>
			<input bind:value={dqReason} placeholder="Reason" maxlength="200" disabled={!enabled} aria-label="Reason" />
			<ConfirmButton
				question="Disqualify {seatName(dqSeat)}? It is out at the end of this hand and ranks below every seat that bust."
				confirmLabel="Disqualify"
				onconfirm={() => send({ type: 'disqualify', seat_id: dqSeat, reason: dqReason.trim() }, `${seatName(dqSeat)} disqualified.`)}
				disabled={!enabled || !dqSeat || !dqReason.trim()}
			>
				Disqualify
			</ConfirmButton>
		</div>

		<form
			class="act"
			onsubmit={(e) => {
				e.preventDefault();
				send({ type: 'set_level', level }, `Level ${level} from the next hand.`);
			}}
		>
			<label for="{uid}-lvl">Blind level</label>
			<input id="{uid}-lvl" type="number" min="1" max={settings.max_level} bind:value={level} disabled={!enabled} />
			<span class="small muted">now {pub.level.level} (blind {pub.level.blind}); from the next hand</span>
			<button disabled={!enabled}>Set level</button>
		</form>
	</div>

	<div class="grid">
		<div class="block">
			<h4>The deal {#if admin.commitment}<code title={admin.commitment}>{shortHash(admin.commitment, 10)}</code>{/if}</h4>
			{#if Object.keys(admin.deal).length}
				<ul class="deal">
					{#each pub.seats.filter((s) => admin.deal[s.seat_id] != null) as s (s.seat_id)}
						<li style:--c={seatColor(s.seat_id)}><span class="who">{s.name}</span><b class="num">{admin.deal[s.seat_id]}</b></li>
					{/each}
				</ul>
				<p class="small">Sum <b class="num">{Object.values(admin.deal).reduce((a, b) => a + b, 0)}</b></p>
			{:else}
				<p class="small muted">No hand is dealt.</p>
			{/if}
		</div>
		<div class="block">
			<h4>Chip checks</h4>
			<p class="small">
				Table {#if admin.ledger.ok}<span class="tag good">balanced</span>{:else}<span class="tag bad">off</span>{/if}<br />
				stacks {chips(admin.ledger.stacks)} + house {chips(admin.ledger.house)} = {chips(admin.ledger.stacks + admin.ledger.house)} of {chips(admin.ledger.total)}
			</p>
			<p class="small">
				Crowd {#if admin.crowd_ledger.ok}<span class="tag good">balanced</span>{:else}<span class="tag bad">off</span>{/if}<br />
				balances {chips(admin.crowd_ledger.balances)} + pool {chips(admin.crowd_ledger.pool)} + house {chips(admin.crowd_ledger.house)} = {chips(admin.crowd_ledger.total)}
			</p>
		</div>
		<div class="block wide">
			<h4>Usage</h4>
			<div class="table-wrap">
				<table>
					<thead><tr><th>Seat</th><th class="r">Calls</th><th class="r">Tokens</th><th class="r">Late</th><th class="r">Invalid</th><th class="r">Failed</th><th class="r">Cost</th></tr></thead>
					<tbody>
						{#each pub.seats as s (s.seat_id)}
							{@const u = admin.usage[s.seat_id]}
							<tr>
								<td class="who" style:color={seatColor(s.seat_id)}>{s.name}</td>
								<td class="r num">{u?.calls ?? 0}</td>
								<td class="r num">{chips(u?.tokens ?? 0)}</td>
								<td class={['r', 'num', { warn: (u?.late ?? 0) > 0 }]}>{u?.late ?? 0}</td>
								<td class={['r', 'num', { warn: (u?.invalid ?? 0) > 0 }]}>{u?.invalid ?? 0}</td>
								<td class={['r', 'num', { warn: (u?.failed ?? 0) > 0 }]}>{u?.failed ?? 0}</td>
								<td class="r num">{u?.cost_usd != null ? `$${u.cost_usd.toFixed(3)}` : '—'}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</div>
		<div class="block wide">
			<h4>
				Last raw answer
				<select value={answerFor} onchange={(e) => (answerSeat = e.currentTarget.value)} aria-label="Seat">
					{#each pub.seats as s (s.seat_id)}<option value={s.seat_id}>{s.name}</option>{/each}
				</select>
			</h4>
			<pre>{answer == null ? 'No answer yet.' : JSON.stringify(answer, null, 2)}</pre>
		</div>
	</div>
</section>

<style>
	.admin {
		display: grid;
		gap: 0.8rem;
	}
	h3,
	h4,
	p {
		margin: 0;
	}
	h4 {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	.done {
		padding: 0.4rem 0.7rem;
		border-radius: var(--radius);
		background: var(--good-bg);
		color: var(--good);
	}
	.actions {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.6rem 1rem;
	}
	.act {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem;
		padding: 0.6rem 0.7rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	.act label,
	.lbl {
		font-weight: 700;
		min-width: 6.5rem;
	}
	.act input:not([type='number']) {
		flex: 1 1 10rem;
		min-width: 0;
	}
	.act input[type='number'] {
		width: 4.5rem;
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 1rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.5rem;
		padding: 0.8rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	.wide {
		grid-column: 1 / -1;
	}
	.deal {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(10rem, 1fr));
		gap: 0.25rem 0.8rem;
	}
	.deal li {
		display: flex;
		justify-content: space-between;
		gap: 0.5rem;
		border-left: 3px solid var(--c);
		padding-left: 0.4rem;
	}
	.who {
		font-weight: 650;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.r {
		text-align: right;
	}
	.warn {
		color: var(--warn);
		font-weight: 800;
	}
	pre {
		margin: 0;
		max-height: 16rem;
		overflow: auto;
		padding: 0.6rem;
		border-radius: var(--radius-sm);
		background: var(--surface);
		font-size: 0.8rem;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	@media (max-width: 900px) {
		.actions,
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
