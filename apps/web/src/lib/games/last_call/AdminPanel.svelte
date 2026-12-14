<script lang="ts">
	// The organizer's panel: the deck, this hand's hidden outcome, every stake (sealed to everyone
	// else), the chip check, each seat's model use, and the organizer's actions: a ruling, voiding
	// the hand, disqualifying a seat, removing a player from the crowd and setting the blind level.
	import type { GameAction, Json } from '../../api/types.ts';
	import ConfirmButton from '../../components/ConfirmButton.svelte';
	import type { LcAdmin, LcPublic, LcSettings } from './types.ts';
	import { ANSWER_WORDS, chips, ratioText, splitTotal, stakeShort } from './view.ts';

	let {
		admin,
		pub,
		settings,
		act,
		enabled,
		seatName
	}: {
		admin: LcAdmin;
		pub: LcPublic;
		settings: LcSettings;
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
	let removeId = $state('');
	let removeReason = $state('');
	let level = $state(1);
	let done = $state<string | null>(null);

	const phase = $derived(pub.clock.phase);
	const handNo = $derived(pub.hand?.number ?? 0);
	const inAgents = $derived(pub.agents.filter((a) => a.status === 'in'));
	const stakes = $derived(
		Object.entries(admin.stakes)
			.map(([pid, s]) => ({ pid, s, total: splitTotal(s), agent: pid.startsWith('seat:') }))
			.sort((a, b) => Number(b.agent) - Number(a.agent) || b.total - a.total)
	);
	const pidName = (pid: string) => {
		if (pid.startsWith('seat:')) return seatName(pid.slice(5));
		const id = pid.slice(5);
		return pub.crowd_board.find((c) => c.spectator_id === id)?.name ?? id;
	};
	const dealtIndex = $derived(handNo > 0 ? handNo - 1 : -1);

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
			<input id="{uid}-ruling" bind:value={ruling} placeholder="Announced to everyone" maxlength="280" disabled={!enabled} />
			<select bind:value={rulingSeat} disabled={!enabled} aria-label="About a seat (optional)">
				<option value="">No seat</option>
				{#each pub.agents as a (a.seat_id)}<option value={a.seat_id}>{a.name}</option>{/each}
			</select>
			<button class="primary" disabled={!enabled || !ruling.trim()}>Announce</button>
		</form>

		<div class="act">
			<span class="lbl">This hand</span>
			<ConfirmButton
				question="Void hand {handNo}? Every stake and the dead money go back, the carry stays, and the hand does not count."
				confirmLabel="Void the hand"
				onconfirm={() => send({ type: 'void_hand' }, `Hand ${handNo} voided.`)}
				disabled={!enabled || !pub.hand || phase === 'payout' || phase === 'break'}
			>
				Void hand {handNo || ''}
			</ConfirmButton>
		</div>

		<div class="act">
			<label for="{uid}-dq">Disqualify</label>
			<select id="{uid}-dq" bind:value={dqSeat} disabled={!enabled}>
				<option value="">Pick a seat</option>
				{#each inAgents as a (a.seat_id)}<option value={a.seat_id}>{a.name}</option>{/each}
			</select>
			<input bind:value={dqReason} placeholder="Reason" maxlength="200" disabled={!enabled} aria-label="Reason for disqualifying" />
			<ConfirmButton
				question="Disqualify {seatName(dqSeat)}? It is out after this hand, its stack frozen, ranked last."
				confirmLabel="Disqualify"
				onconfirm={() => send({ type: 'disqualify', seat_id: dqSeat, reason: dqReason.trim() }, `${seatName(dqSeat)} disqualified.`)}
				disabled={!enabled || !dqSeat || !dqReason.trim()}
			>
				Disqualify
			</ConfirmButton>
		</div>

		<div class="act">
			<label for="{uid}-rm">Remove a player</label>
			<input id="{uid}-rm" bind:value={removeId} placeholder="Spectator id, e.g. c12" maxlength="40" disabled={!enabled} />
			<input bind:value={removeReason} placeholder="Reason" maxlength="200" disabled={!enabled} aria-label="Reason for removing" />
			<ConfirmButton
				question="Remove player {removeId.trim()}? They are out after this hand, their stack frozen, ranked last."
				confirmLabel="Remove"
				onconfirm={() => send({ type: 'remove_player', spectator_id: removeId.trim(), reason: removeReason.trim() }, `Player ${removeId.trim()} removed.`)}
				disabled={!enabled || !removeId.trim() || !removeReason.trim()}
			>
				Remove
			</ConfirmButton>
		</div>

		<form
			class="act"
			onsubmit={(e) => {
				e.preventDefault();
				send({ type: 'set_level', level }, `Level ${level} from the next deal.`);
			}}
		>
			<label for="{uid}-lvl">Blind level</label>
			<input id="{uid}-lvl" type="number" min="1" max={settings.blind_max_level} bind:value={level} disabled={!enabled} />
			<span class="small muted">now {pub.level.level} (blind {chips(pub.level.blind)}); from the next deal</span>
			<button disabled={!enabled}>Set level</button>
		</form>
	</div>

	<div class="grid">
		<div class="block">
			<h4>This hand's outcome <span class="muted">hidden from everyone else until the hour plays</span></h4>
			{#if admin.hand_outcome}
				<p class="outcome">
					<b>{ANSWER_WORDS[admin.hand_outcome.answer].title}</b>
					· {admin.hand_outcome.drained_at_min != null ? `drained at +${admin.hand_outcome.drained_at_min} min` : ratioText(admin.hand_outcome.ratio)}
				</p>
			{:else}
				<p class="small muted">No hand is dealt.</p>
			{/if}
			<h4>The deck</h4>
			<ol class="deck">
				{#each admin.deck as id, i (i)}<li class={{ past: i < dealtIndex, now: i === dealtIndex }}><code>{id}</code></li>{/each}
			</ol>
		</div>
		<div class="block">
			<h4>Chip check</h4>
			<p class="small">
				{#if admin.ledger.ok}<span class="tag good">balanced</span>{:else}<span class="tag bad">off</span>{/if}
				stacks {chips(admin.ledger.stacks)} + pool {chips(admin.ledger.pool)} + carry {chips(admin.ledger.carry)} = {chips(admin.ledger.stacks + admin.ledger.pool + admin.ledger.carry)} of {chips(admin.ledger.minted)} minted
			</p>
			<h4>Model use</h4>
			<table class="usage">
				<thead><tr><th>Seat</th><th>Calls</th><th>Tokens</th><th>Late</th><th>Invalid</th><th>Cost</th></tr></thead>
				<tbody>
					{#each Object.entries(admin.usage) as [seat, u] (seat)}
						<tr><td>{seatName(seat)}</td><td class="num">{u.calls}</td><td class="num">{chips(u.tokens)}</td><td class="num">{u.late}</td><td class="num">{u.invalid}</td><td class="num">{u.cost_usd != null ? `$${u.cost_usd.toFixed(4)}` : '—'}</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
		<div class="block stakes">
			<h4>Every stake this hand <span class="muted">{stakes.length}</span></h4>
			{#if stakes.length}
				<ul>
					{#each stakes as s (s.pid)}
						<li class={{ agent: s.agent }}><span class="who">{pidName(s.pid)}</span><span class="num">{stakeShort(s.s)}</span></li>
					{/each}
				</ul>
			{:else}
				<p class="small muted">No stakes yet.</p>
			{/if}
		</div>
	</div>
</section>

<style>
	.admin {
		display: grid;
		gap: 0.8rem;
	}
	h3 {
		margin: 0;
	}
	.done {
		margin: 0;
		color: var(--good);
	}
	.actions {
		display: grid;
		gap: 0.5rem;
	}
	.act {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.45rem;
	}
	.act label,
	.lbl {
		min-width: 8rem;
		font-weight: 700;
	}
	.act input:not([type='number']) {
		flex: 1 1 12rem;
		min-width: 8rem;
	}
	.act input[type='number'] {
		width: 5rem;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr) minmax(0, 1fr);
		gap: 0.8rem;
	}
	.block {
		padding: 0.7rem 0.85rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	h4 {
		margin: 0 0 0.4rem;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	h4 .muted {
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
	}
	h4:not(:first-child) {
		margin-top: 0.8rem;
	}
	.outcome {
		margin: 0;
		font-size: 1.05rem;
	}
	.deck {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem;
	}
	.deck li {
		padding: 0.05rem 0.3rem;
		border-radius: 4px;
		background: var(--surface-3);
	}
	.deck li.past {
		opacity: 0.45;
	}
	.deck li.now {
		outline: 2px solid #b9862f;
	}
	.usage {
		width: 100%;
		font-size: 0.82rem;
		border-collapse: collapse;
	}
	.usage th {
		text-align: left;
		font-size: 0.68rem;
		color: var(--text-3);
		font-weight: 700;
	}
	.usage td,
	.usage th {
		padding: 0.15rem 0.3rem;
	}
	.stakes ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.1rem;
		max-height: 18rem;
		overflow: auto;
		font-size: 0.82rem;
	}
	.stakes li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 0.5rem;
	}
	.stakes .who {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.stakes li .num {
		white-space: nowrap;
	}
	.stakes li.agent .who {
		font-weight: 800;
	}
	.who {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	@media (max-width: 1000px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
