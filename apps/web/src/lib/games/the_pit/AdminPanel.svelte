<script lang="ts">
	// The organizer's panel: the dealer's plan for the round (secret until the reveal), the token
	// and crowd-chip checks, each seat's usage, the last raw answer per seat, and the organizer's
	// actions: a ruling, striking a room line, ending the round now and disqualifying a seat.
	import type { GameAction, Json } from '../../api/types.ts';
	import ConfirmButton from '../../components/ConfirmButton.svelte';
	import { seatColor } from '../../show/seats.ts';
	import Token from './Token.svelte';
	import TokenBag from './TokenBag.svelte';
	import type { PitAdmin, PitPublic } from './types.ts';
	import { chips, kindColor, kindOrder } from './view.ts';

	let {
		admin,
		pub,
		act,
		enabled,
		seatName
	}: {
		admin: PitAdmin;
		pub: PitPublic;
		act: (action: GameAction) => Promise<Json>;
		/** False during a replay or outside a running stage. */
		enabled: boolean;
		seatName: (id: string | null) => string;
	} = $props();

	const uid = $props.id();
	let ruling = $state('');
	let rulingSeat = $state('');
	let strikeId = $state('');
	let dqSeat = $state('');
	let dqReason = $state('');
	let answerSeat = $state('');
	let done = $state<string | null>(null);

	const inSeats = $derived(pub.seats.filter((s) => s.status !== 'out'));
	const answerFor = $derived(answerSeat || pub.seats[0]?.seat_id || '');
	const answer = $derived(admin.answers[answerFor] ?? null);
	const lines = $derived(pub.room.filter((l) => !l.struck).slice(-25).reverse());
	const kinds = $derived(Object.keys(admin.ledger.kinds).sort((a, b) => kindOrder(pub.kinds).indexOf(a) - kindOrder(pub.kinds).indexOf(b)));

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
			<input id="{uid}-ruling" bind:value={ruling} placeholder="Announced to the room" maxlength="280" disabled={!enabled} />
			<select bind:value={rulingSeat} disabled={!enabled} aria-label="About a seat (optional)">
				<option value="">No seat</option>
				{#each pub.seats as s (s.seat_id)}<option value={s.seat_id}>{s.name}</option>{/each}
			</select>
			<button class="primary" disabled={!enabled || !ruling.trim()}>Announce</button>
		</form>

		<div class="act">
			<label for="{uid}-strike">Strike a line</label>
			<select id="{uid}-strike" bind:value={strikeId} disabled={!enabled}>
				<option value="">Pick a line</option>
				{#each lines as l (l.id)}<option value={String(l.id)}>#{l.id} {l.by === 'crowd' ? `crowd · ${l.name}` : l.name}: {l.text.slice(0, 50)}</option>{/each}
			</select>
			<ConfirmButton question="Strike line #{strikeId}? It leaves the screen and every later observation. A crowd post is not refunded." confirmLabel="Strike" onconfirm={() => send({ type: 'strike', msg_id: Number(strikeId) }, `Line #${strikeId} struck.`)} disabled={!enabled || !strikeId}>
				Strike
			</ConfirmButton>
		</div>

		<div class="act">
			<span class="lbl">This round</span>
			<ConfirmButton question="End round {pub.round} now? Trading stops at once and the reveal starts; points stand as they are." confirmLabel="End the round" onconfirm={() => send({ type: 'end_round' }, `Round ${pub.round} ended.`)} disabled={!enabled || pub.clock.phase !== 'trading'}>
				End round {pub.round} now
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
				question="Disqualify {seatName(dqSeat)}? It gets no more calls, its offers are withdrawn and its bag is frozen for the rest of the round."
				confirmLabel="Disqualify"
				onconfirm={() => send({ type: 'disqualify', seat_id: dqSeat, reason: dqReason.trim() }, `${seatName(dqSeat)} disqualified.`)}
				disabled={!enabled || !dqSeat || !dqReason.trim()}
			>
				Disqualify
			</ConfirmButton>
		</div>
	</div>

	<div class="grid">
		<div class="block">
			<h4>The dealer's plan <span class="small muted">{admin.plan.length} swaps · secret until the reveal</span></h4>
			{#if admin.plan.length}
				<ul class="plan">
					{#each admin.plan as s, i (i)}
						<li>
							<b style:color={seatColor(s.a)}>{seatName(s.a)}</b>
							<TokenBag bag={s.a_gives} kinds={pub.kinds} size={12} />
							<span class="muted">⇄</span>
							<TokenBag bag={s.b_gives} kinds={pub.kinds} size={12} />
							<b style:color={seatColor(s.b)}>{seatName(s.b)}</b>
						</li>
					{/each}
				</ul>
			{:else}
				<p class="small muted">Nothing is dealt.</p>
			{/if}
		</div>
		<div class="block">
			<h4>Checks</h4>
			<p class="small">
				Tokens {#if admin.ledger.ok}<span class="tag good">conserved</span>{:else}<span class="tag bad">off</span>{/if}
			</p>
			<ul class="kinds">
				{#each kinds as k (k)}
					{@const v = admin.ledger.kinds[k]}
					<li class={{ off: v.total !== v.expected }}><Token kind={k} color={kindColor(pub.kinds, k)} size={12} /> {k} <span class="num">{v.total} of {v.expected}</span></li>
				{/each}
			</ul>
			<p class="small">
				Crowd chips {#if admin.crowd_ledger.ok}<span class="tag good">balanced</span>{:else}<span class="tag bad">off</span>{/if}<br />
				balances {chips(admin.crowd_ledger.balances)} + pot {chips(admin.crowd_ledger.pot)} + house {chips(admin.crowd_ledger.house)} = {chips(admin.crowd_ledger.balances + admin.crowd_ledger.pot + admin.crowd_ledger.house)} of {chips(admin.crowd_ledger.total)}
			</p>
		</div>
		<div class="block wide">
			<h4>Usage</h4>
			<div class="table-wrap">
				<table>
					<thead><tr><th>Seat</th><th class="r">Calls</th><th class="r">Tokens</th><th class="r">Late</th><th class="r">Invalid</th><th class="r">Refused</th><th class="r">Cost</th></tr></thead>
					<tbody>
						{#each pub.seats as s (s.seat_id)}
							{@const u = admin.usage[s.seat_id]}
							<tr>
								<td class="who" style:color={seatColor(s.seat_id)}>{s.name}</td>
								<td class="r num">{u?.calls ?? 0}</td>
								<td class="r num">{chips(u?.tokens ?? 0)}</td>
								<td class={['r', 'num', { warn: (u?.late ?? 0) > 0 }]}>{u?.late ?? 0}</td>
								<td class={['r', 'num', { warn: (u?.invalid ?? 0) > 0 }]}>{u?.invalid ?? 0}</td>
								<td class="r num">{s.stats.refused}</td>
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
	.act input,
	.act select {
		flex: 1 1 10rem;
		min-width: 0;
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
	.plan,
	.kinds {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.25rem;
		font-size: 0.86rem;
	}
	.plan li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem;
	}
	.kinds {
		grid-template-columns: repeat(auto-fill, minmax(8rem, 1fr));
	}
	.kinds li {
		display: flex;
		align-items: center;
		gap: 0.3rem;
	}
	.kinds li.off {
		color: var(--bad);
		font-weight: 800;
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
