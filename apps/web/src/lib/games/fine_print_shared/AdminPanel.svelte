<script lang="ts">
	// The organizer's panel: crowd lines waiting to go live, with their text (seen only here and by
	// the author), each with Blank and Block; the live lines with Blank; the chips ledger and the
	// exchange's checks; model usage; and a control per organizer action: a ruling, ending the
	// window, voiding the heat, disqualifying a seat, posting a prompt for a seat.
	import type { GameAction, Json } from '../../api/types.ts';
	import { utf8Length } from '../../bytes.ts';
	import ConfirmButton from '../../components/ConfirmButton.svelte';
	import { countdownText } from '../../show/format.ts';
	import { seatColor } from '../../show/seats.ts';
	import type { FpAdmin, FpPublic } from './types.ts';
	import { chips, price, type CrowdRow } from './view.ts';

	let {
		admin,
		pub,
		rows,
		act,
		enabled,
		seatName,
		fanName,
		now,
		since
	}: {
		admin: FpAdmin;
		pub: FpPublic;
		rows: CrowdRow[];
		act: (action: GameAction) => Promise<Json>;
		/** False during a replay or outside a running stage. */
		enabled: boolean;
		seatName: (id: string | null) => string;
		fanName: (id: string) => string;
		now: number;
		since: number;
	} = $props();

	const uid = $props.id();
	let ruling = $state('');
	let rulingSeat = $state('');
	let dqSeat = $state('');
	let dqReason = $state('');
	let voidReason = $state('');
	let postSeat = $state('');
	let postText = $state('');
	let blankReason = $state('off topic');
	let done = $state<string | null>(null);

	const live = $derived(pub.seats.filter((s) => s.status !== 'out'));
	const postable = $derived(live.filter((s) => s.kind !== 'crowd'));
	const usage = $derived(Object.entries(admin.usage).sort((a, b) => a[0].localeCompare(b[0])));
	const totalCost = $derived(usage.reduce((n, [, u]) => n + (u.cost_usd ?? 0), 0));
	const liveLines = $derived(rows.filter((r) => !r.removed && !r.empty));

	async function send(action: GameAction, ok: string) {
		done = null;
		const r = await act(action);
		if (r != null) done = ok;
	}
	const blank = (line: number) => send({ type: 'blank_line', line, reason: blankReason.trim() || 'removed' }, `Line ${line} blanked.`);
	const block = (id: string) => send({ type: 'block_spectator', spectator_id: id, reason: blankReason.trim() || 'blocked' }, `${fanName(id)} is blocked and their lines are down.`);
</script>

<section class="admin" aria-label="Organizer">
	<header>
		<h3>Organizer</h3>
		<span class="tiny muted">show clock {countdownText(now)}{#if admin.fair != null}{' · '}fair value {price(admin.fair)} (hidden){/if}</span>
	</header>

	<div class="cols">
		<div class="block">
			<h4>Crowd lines waiting <span class="tiny muted">only you and the author see this text</span></h4>
			<label class="reason small">Reason for a blank or a block <input type="text" bind:value={blankReason} maxlength="120" /></label>
			{#if admin.pending.length}
				<ul class="pending">
					{#each admin.pending as p (p.line)}
						<li>
							<span class="ln num">{p.line}</span>
							<span class="txt" dir="auto">{p.text}</span>
							<span class="who small"><span dir="auto">{fanName(p.spectator_id)}</span> · live in <span class="num">{countdownText(Math.max(0, p.live_at_ms - now - since))}</span></span>
							<span class="btns">
								<button class="small danger" disabled={!enabled} onclick={() => blank(p.line)}>Blank</button>
								<ConfirmButton question="Block {fanName(p.spectator_id)}? All their lines go down and they can no longer act." confirmLabel="Block" disabled={!enabled} small onconfirm={() => block(p.spectator_id)}>Block</ConfirmButton>
							</span>
						</li>
					{/each}
				</ul>
			{:else}
				<p class="small muted">Nothing waiting.</p>
			{/if}
			<h4>Live lines</h4>
			<ul class="pending">
				{#each liveLines as r (r.line)}
					<li>
						<span class="ln num">{r.line}</span>
						<span class="txt" dir="auto">{r.text}</span>
						<span class="who small" dir="auto">{r.authorName ?? 'house'}</span>
						<span class="btns">
							<ConfirmButton question="Blank line {r.line} for good? Its author gets no refund and loses their pot shares for it." confirmLabel="Blank" disabled={!enabled} small onconfirm={() => blank(r.line)}>Blank</ConfirmButton>
							{#if r.author}<ConfirmButton question="Block {r.authorName}? All their lines go down and they can no longer act." confirmLabel="Block" disabled={!enabled} small onconfirm={() => block(r.author!)}>Block</ConfirmButton>{/if}
						</span>
					</li>
				{:else}
					<li class="small muted">No live lines.</li>
				{/each}
			</ul>
			{#if admin.blocked.length}<p class="small">Blocked: {#each admin.blocked as b, i (b)}{i ? ', ' : ''}<span dir="auto">{fanName(b)}</span>{/each}</p>{/if}
		</div>

		<div class="block">
			<h4>Checks</h4>
			<ul class="checks">
				{#each [['cash_sum_zero', 'Exchange cash sums to zero'], ['positions_net_zero', 'Positions net to zero'], ['bank_ok', 'The bank holds']] as const as [k, label] (k)}
					<li class={admin.exchange[k] ? 'ok' : 'bad'}><b>{admin.exchange[k] ? '✓' : '✕'} {label}</b></li>
				{/each}
				{#if admin.crowd_ledger}
					{@const l = admin.crowd_ledger}
					<li class={l.ok ? 'ok' : 'bad'}>
						<b>{l.ok ? '✓ Crowd chips add up' : '✕ Crowd chips do not add up'}</b>
						<span class="num small">balances {chips(l.balances)} + pool {chips(l.pool)} + pot {chips(l.pot)} + house {chips(l.house)} = minted {chips(l.minted)}</span>
					</li>
				{/if}
			</ul>
			<h4>Model usage</h4>
			<table>
				<thead><tr><th>Purpose</th><th class="r">Calls</th><th class="r">Tokens</th><th class="r">Cost</th></tr></thead>
				<tbody>
					{#each usage as [k, u] (k)}
						<tr><td>{k}</td><td class="r num">{u.calls.toLocaleString('en-US')}</td><td class="r num">{u.tokens.toLocaleString('en-US')}</td><td class="r num">{u.cost_usd != null ? `$${u.cost_usd.toFixed(4)}` : '—'}</td></tr>
					{:else}
						<tr><td colspan="4" class="muted">No calls yet.</td></tr>
					{/each}
				</tbody>
				{#if usage.length > 1}<tfoot><tr><td>All</td><td></td><td></td><td class="r num">${totalCost.toFixed(4)}</td></tr></tfoot>{/if}
			</table>
			{#if admin.regimes.length}
				<h4>This heat's market <span class="tiny muted">hidden until the heat ends</span></h4>
				<p class="small num">{#each admin.regimes as r, i (i)}{i ? ' → ' : ''}<b>{r.kind}</b> at {countdownText(Math.max(0, r.at_ms))}{/each} <span class="muted">on the show clock</span></p>
			{/if}
		</div>
	</div>

	<div class="block actions">
		<h4>Actions</h4>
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
			<ConfirmButton question="End this rewrite window now? The next heat starts with the prompts as posted." confirmLabel="End the window" disabled={!enabled || pub.clock.phase !== 'window'} small onconfirm={() => send({ type: 'end_window' }, 'The window ends now.')}>End the window</ConfirmButton>
			<input type="text" placeholder="Reason to void the heat" bind:value={voidReason} disabled={!enabled} aria-label="Reason to void the heat" />
			<ConfirmButton question="Void heat {pub.heat?.n ?? ''}? It restarts on a fresh market with the same prompts and picks; a heat can be voided once." confirmLabel="Void the heat" disabled={!enabled || pub.clock.phase !== 'heat' || !voidReason.trim()} small onconfirm={() => send({ type: 'void_heat', reason: voidReason.trim() }, 'The heat is void and restarts.')}>Void the heat</ConfirmButton>
		</div>
		<div class="row">
			<label for="{uid}-dq">Disqualify</label>
			<select id="{uid}-dq" bind:value={dqSeat} disabled={!enabled}>
				<option value="">Choose a seat…</option>
				{#each live as s (s.seat_id)}<option value={s.seat_id}>{s.name}</option>{/each}
			</select>
			<input type="text" placeholder="Reason" bind:value={dqReason} disabled={!enabled} aria-label="Reason" />
			<ConfirmButton question="Disqualify {seatName(dqSeat)}? Its copies close, it ranks last, picks on it are refunded and its prompt is hidden." confirmLabel="Disqualify" disabled={!enabled || !dqSeat || !dqReason.trim()} small onconfirm={() => send({ type: 'disqualify', seat_id: dqSeat, reason: dqReason.trim() }, `${seatName(dqSeat)} is disqualified.`)}>Disqualify</ConfirmButton>
		</div>
		<div class="row top">
			<label for="{uid}-post">Post a prompt for a seat</label>
			<select bind:value={postSeat} disabled={!enabled} aria-label="Seat">
				<option value="">Choose a seat…</option>
				{#each postable as s (s.seat_id)}<option value={s.seat_id} style:color={seatColor(s.seat_id)}>{s.name}</option>{/each}
			</select>
			<textarea id="{uid}-post" rows="3" bind:value={postText} disabled={!enabled} dir="auto" placeholder="Only in a rewrite window; it plays from the next heat"></textarea>
			<span class="tiny muted num">{utf8Length(postText).toLocaleString('en-US')} bytes</span>
			<button class="small" disabled={!enabled || !postSeat || !postText.trim() || pub.clock.phase !== 'window'} onclick={() => send({ type: 'post_prompt', seat_id: postSeat, text: postText }, `Posted for ${seatName(postSeat)}.`)}>Post</button>
		</div>
		{#if done}<p class="done" role="status">{done}</p>{/if}
	</div>
</section>

<style>
	.admin {
		display: grid;
		gap: 0.8rem;
		container: fpadmin / inline-size;
	}
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.8rem;
	}
	h3,
	h4,
	p {
		margin: 0;
	}
	h4 {
		font-size: 0.85rem;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr);
		gap: 1rem;
	}
	@container fpadmin (max-width: 860px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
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
	.reason {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		flex-wrap: wrap;
	}
	.reason input {
		flex: 1 1 10rem;
	}
	.pending {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.3rem;
	}
	.pending li {
		display: grid;
		grid-template-columns: 1.6rem minmax(0, 1fr) auto;
		grid-template-areas: 'n t b' 'n w b';
		align-items: center;
		gap: 0.1rem 0.5rem;
		padding: 0.35rem 0.5rem;
		border-radius: var(--radius-sm);
		background: var(--surface);
		border: 1px solid var(--border);
	}
	.ln {
		grid-area: n;
		font-weight: 850;
		text-align: right;
	}
	.txt {
		grid-area: t;
		min-width: 0;
		overflow-wrap: anywhere;
		unicode-bidi: plaintext;
		white-space: pre-wrap;
	}
	.who {
		grid-area: w;
		color: var(--text-2);
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.btns {
		grid-area: b;
		display: flex;
		gap: 0.3rem;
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
	.row.top {
		align-items: flex-start;
	}
	.row label {
		min-width: 9rem;
		font-weight: 650;
	}
	.row select {
		flex: 0 1 14rem;
		min-width: 0;
	}
	.row input[type='text'] {
		flex: 1 1 14rem;
		min-width: 10rem;
	}
	.row textarea {
		flex: 1 1 18rem;
		min-width: 10rem;
	}
	.done {
		color: var(--good);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
</style>
