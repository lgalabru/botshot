<script lang="ts">
	// A spectator's console: the chips held, the lines they write, the overwrite form (choose a
	// line here or in the crowd's column, write, see the bytes, the fee and the hold before it goes
	// live), and the picks for the next heat with what each seat would pay. Every rule is read from
	// the document or the match's settings; the game checks again and has the last word.
	import type { GameAction, Json } from '../../api/types.ts';
	import { utf8Length } from '../../bytes.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import { sendAs } from './send.ts';
	import type { FpPublic, FpSettings, SpectatorMine } from './types.ts';
	import { chips, multiple, overwriteProblem, pickHeat, pickProblem, pickRows, type CrowdRow } from './view.ts';

	let {
		me,
		pub,
		settings,
		rows,
		matchId,
		act,
		enabled,
		now,
		since,
		chosen = $bindable(null)
	}: {
		me: SpectatorMine;
		pub: FpPublic;
		settings: FpSettings;
		rows: CrowdRow[];
		matchId: string;
		act: (action: GameAction) => Promise<Json>;
		enabled: boolean;
		/** The document's show clock. */
		now: number;
		/** Show time since the document was written, for the countdowns. */
		since: number;
		chosen?: number | null;
	} = $props();

	const uid = $props.id();
	let text = $state('');
	let busy = $state<'line' | 'pick' | null>(null);
	let lineNote = $state<{ text: string; tone: 'good' | 'bad' } | null>(null);
	let pickNote = $state<{ text: string; tone: 'good' | 'bad' } | null>(null);
	let pickSeat = $state<string | null>(null);
	let stake = $state(25);
	// The game publishes a line's byte limit. An older match's document has none: there the limit
	// is learned from the first refusal that names it.
	let learnedCap = $state<number | null>(null);
	const lineCap = $derived(pub.crowd?.line_bytes ?? learnedCap);

	const line = $derived(chosen != null ? (pub.crowd?.lines.find((l) => l.line === chosen) ?? null) : null);
	const row = $derived(chosen != null ? (rows.find((r) => r.line === chosen) ?? null) : null);
	const used = $derived(utf8Length(text));
	const cooldown = $derived(Math.max(0, me.cooldown_in_ms - since));
	const problem = $derived(overwriteProblem(pub, { ...me, cooldown_in_ms: cooldown }, settings, chosen, text, lineCap ?? Infinity));
	const picks = $derived(pickRows(pub));
	const pickFor = $derived(pickHeat(pub));
	const myPicks = $derived.by(() => {
		const by = new Map<string, number>();
		for (const p of me.picks) if (p.heat === pickFor) by.set(p.seat_id, (by.get(p.seat_id) ?? 0) + p.stake);
		return [...by].map(([seat_id, stake]) => ({ seat_id, stake }));
	});
	const pProblem = $derived(pickProblem(pub, me, pickSeat, stake));
	const holdS = $derived(Math.round(settings.line_hold_ms / 1000));
	const pendingLeft = $derived(me.pending ? Math.max(0, me.pending.live_at_ms - now - since) : 0);
	const fmtS = (ms: number) => `${Math.ceil(ms / 1000)} s`;

	async function overwrite() {
		if (problem || !line) return;
		busy = 'line';
		lineNote = null;
		const r = await sendAs(matchId, 'spectator', { type: 'overwrite_line', line: line.line, text, expect_version: line.version }, act);
		busy = null;
		if (r.ok) {
			const res = (r.result ?? {}) as { fee?: number; balance?: number; live_at_ms?: number; next_fee?: number };
			lineNote = { text: `Line ${line.line} is yours for ${chips(res.fee ?? 0)}. It waits ${holdS} s for the organizer, then goes live from the next turn.`, tone: 'good' };
			text = '';
		} else {
			const most = /the most is (\d+)/.exec(r.message)?.[1];
			if (most) learnedCap = Number(most);
			lineNote = { text: r.message, tone: 'bad' };
		}
	}

	async function pick() {
		if (pProblem || !pickSeat) return;
		busy = 'pick';
		pickNote = null;
		const seat = pickSeat;
		const r = await sendAs(matchId, 'spectator', { type: 'pick', seat_id: seat, stake }, act);
		busy = null;
		if (r.ok) {
			const res = (r.result ?? {}) as { heat?: number; pool?: number };
			pickNote = { text: `${chips(stake)} on ${pub.seats.find((s) => s.seat_id === seat)?.name ?? seat} for heat ${res.heat ?? pickFor}. The pool is ${chips(res.pool ?? 0)}.`, tone: 'good' };
		} else pickNote = { text: r.message, tone: 'bad' };
	}
</script>

<section class="spec" aria-labelledby="{uid}-h">
	<header>
		<h3 id="{uid}-h">You · <span dir="auto">{me.name || 'spectator'}</span></h3>
		<dl class="stats num">
			<div><dt>Chips</dt><dd class="big">{chips(me.balance)}</dd></div>
			<div><dt>Fees paid</dt><dd>{chips(me.fees_paid)}</dd></div>
			<div><dt>Won</dt><dd>{chips(me.won)}</dd></div>
			<div><dt>Line shares</dt><dd>{me.shares}</dd></div>
		</dl>
	</header>
	{#if me.blocked}<p class="notice bad" role="alert">The organizer has blocked you: your lines were taken down and you can no longer act.</p>{/if}

	<div class="grid">
		<div class="block">
			<h4>Overwrite a crowd line</h4>
			<p class="small muted">
				You may write {settings.hold_max} lines at a time, one overwrite every {Math.round(settings.cooldown_ms / 1000)} s. The fee doubles with each overwrite of a line in the last {Math.round(settings.fee_window_ms / 1000)} s; fees build the pot the line authors share.
			</p>
			{#if me.held.length || me.pending}
				<p class="held small">
					Your lines: {#each me.held as l, i (l)}{i ? ', ' : ''}<b>{l}</b>{/each}{#if !me.held.length}none live{/if}
					{#if me.pending}· line <b>{me.pending.line}</b> waiting, live in about <span class="num">{fmtS(pendingLeft)}</span>{/if}
				</p>
			{/if}
			<label for="{uid}-line">Line</label>
			<div class="lines" role="radiogroup" aria-label="Choose a line">
				{#each rows as r (r.line)}
					<button
						type="button"
						role="radio"
						aria-checked={chosen === r.line}
						class={['ln', { on: chosen === r.line, mine: r.mine, busy: r.pending != null, removed: r.removed }]}
						title={r.removed ? 'Removed by the organizer' : r.pending ? 'An overwrite is waiting to go live' : `Next overwrite costs ${chips(r.nextFee)}`}
						onclick={() => (chosen = r.line)}
					>
						<span class="n num">{r.line}</span>
						<span class="f num">{chips(r.nextFee)}</span>
					</button>
				{/each}
			</div>
			{#if row}
				<p class="now small">
					Now: {#if row.removed}<i>removed by the organizer</i>{:else if row.empty}<i>empty</i>{:else}<span class="t" dir="auto">{row.text}</span>{/if}
					{#if row.authorName}<span class="muted"> · by <span dir="auto">{row.authorName}</span></span>{/if}
				</p>
			{/if}
			<input id="{uid}-line" type="text" bind:value={text} placeholder={chosen ? `New text for line ${chosen}` : 'Choose a line first'} dir="auto" disabled={!enabled || me.blocked} aria-describedby="{uid}-lc" oninput={() => (lineNote = null)} />
			<div class="foot">
				<span id="{uid}-lc" class={['count', 'num', { over: lineCap != null && used > lineCap }]}>{used} {lineCap != null ? `/ ${lineCap} bytes` : used === 1 ? 'byte' : 'bytes'}</span>
				{#if line}<span class="fee num">Fee <b>{chips(line.next_fee)}</b> · live {holdS} s after the organizer's hold</span>{/if}
				<button type="button" class="primary small" disabled={!enabled || busy != null || problem != null} title={problem ?? ''} onclick={overwrite}>{busy === 'line' ? 'Sending…' : 'Overwrite'}</button>
			</div>
			<p class={['why', 'small', lineNote?.tone ?? 'muted']} role={lineNote?.tone === 'bad' ? 'alert' : 'status'}>{lineNote?.text ?? (enabled ? (problem ?? 'Ready. Your text is public once it goes live.') : 'Overwrites work while the match is running.')}</p>
		</div>

		<div class="block">
			<h4>Pick the winner of heat {pickFor}</h4>
			<p class="small muted">Stakes form the pool; it is split over the stakes on the heat's winner. Picks open with the window before a heat and close {Math.round(settings.picks_close_ms / 1000)} s into it.</p>
			<ol class="seats">
				{#each picks as p (p.seat_id)}
					<li>
						<button type="button" class={['seat', { on: pickSeat === p.seat_id }]} style:--c={seatColor(p.seat_id)} aria-pressed={pickSeat === p.seat_id} onclick={() => (pickSeat = p.seat_id)}>
							<SeatAvatar seatId={p.seat_id} size={20} />
							<span class="nm" dir="auto">{p.name}</span>
							<span class="st num">{chips(p.stake)}</span>
							<span class="px num">{p.pays != null ? multiple(p.pays) : 'first in'}</span>
						</button>
					</li>
				{/each}
			</ol>
			<div class="foot">
				<label class="stake">Stake <input type="number" min="1" step="1" bind:value={stake} disabled={!enabled || me.blocked} class="num" /></label>
				<button type="button" class="primary small" disabled={!enabled || busy != null || pProblem != null} title={pProblem ?? ''} onclick={pick}>{busy === 'pick' ? 'Sending…' : 'Pick'}</button>
			</div>
			<p class={['why', 'small', pickNote?.tone ?? 'muted']} role={pickNote?.tone === 'bad' ? 'alert' : 'status'}>{pickNote?.text ?? (enabled ? (pProblem ?? 'Ready.') : 'Picks work while the match is running.')}</p>
			{#if myPicks.length}
				<p class="small">Your picks on heat {pickFor}: {#each myPicks as p, i (p.seat_id)}{i ? ', ' : ''}<b class="num">{chips(p.stake)}</b> on <span dir="auto">{pub.seats.find((s) => s.seat_id === p.seat_id)?.name ?? p.seat_id}</span>{/each}</p>
			{/if}
		</div>
	</div>
</section>

<style>
	.spec {
		display: grid;
		gap: 0.7rem;
		container: fpspec / inline-size;
	}
	header {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		align-items: center;
		gap: 0.6rem 1rem;
	}
	h3 {
		margin: 0;
		font-size: 1.1rem;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.stats {
		display: flex;
		gap: 1.1rem;
		margin: 0;
	}
	.stats div {
		display: grid;
	}
	dt {
		font-size: 0.66rem;
		font-weight: 850;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	dd {
		margin: 0;
		font-weight: 800;
	}
	dd.big {
		font-size: 1.35rem;
		color: var(--gold);
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 1rem;
	}
	@container fpspec (max-width: 760px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
		.stats {
			gap: 0.8rem;
		}
	}
	.block {
		display: grid;
		gap: 0.45rem;
		align-content: start;
		min-width: 0;
	}
	h4 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	p {
		margin: 0;
	}
	.lines {
		display: grid;
		grid-template-columns: repeat(5, minmax(0, 1fr));
		gap: 0.3rem;
	}
	.ln {
		display: grid;
		justify-items: center;
		gap: 0;
		padding: 0.25rem 0.1rem;
		min-width: 0;
		font-size: 0.85rem;
		line-height: 1.15;
	}
	.ln .n {
		font-weight: 850;
		font-size: 1rem;
	}
	.ln .f {
		font-size: 0.7rem;
		color: var(--text-2);
	}
	.ln.on {
		border-color: var(--fp, var(--accent));
		box-shadow: 0 0 0 1px var(--fp, var(--accent));
		background: color-mix(in srgb, var(--fp, var(--accent)) 14%, var(--surface-2));
	}
	.ln.mine .n {
		color: var(--gold);
	}
	.ln.busy {
		border-style: dashed;
	}
	.ln.removed .n {
		color: var(--text-3);
		text-decoration: line-through;
	}
	.now {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.now .t {
		unicode-bidi: plaintext;
		white-space: pre-wrap;
	}
	input[type='text'] {
		width: 100%;
		box-sizing: border-box;
	}
	.foot {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0.4rem 0.7rem;
	}
	.count {
		font-size: 0.85rem;
		font-weight: 700;
		color: var(--text-2);
	}
	.count.over {
		color: var(--bad);
	}
	.fee {
		font-size: 0.85rem;
		color: var(--text-2);
	}
	.fee b {
		color: var(--text);
	}
	.why.bad {
		color: var(--bad);
	}
	.why.good {
		color: var(--good);
	}
	.held b {
		color: var(--gold);
	}
	.seats {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.25rem;
	}
	.seat {
		width: 100%;
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto 3.4rem;
		align-items: center;
		gap: 0.5rem;
		padding: 0.3rem 0.5rem;
		text-align: left;
		border-left: 3px solid var(--c);
	}
	.seat.on {
		background: color-mix(in srgb, var(--c) 16%, var(--surface-2));
		box-shadow: 0 0 0 1px var(--c);
	}
	.nm {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-weight: 700;
	}
	.st {
		color: var(--text-2);
		font-size: 0.85rem;
	}
	.px {
		text-align: right;
		font-weight: 800;
		color: var(--gold);
		font-size: 0.85rem;
	}
	.stake {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.9rem;
	}
	.stake input {
		width: 6rem;
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
</style>
