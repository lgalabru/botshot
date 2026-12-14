<script lang="ts">
	// The organizer's panel: what is hidden (the ingredient, its decoys and the twist), the scorer,
	// the ledger checks for credits and crowd chips, and a button per organizer action: end
	// training now, a ruling, disqualify, and a pit stop, a return or an upload for any seat.
	import type { GameAction, Json } from '../../api/types.ts';
	import type { Upload } from '../act.ts';
	import type { SiAdmin, SiPublic, SiSettings } from './types.ts';
	import { credits, kib, refusalWords, structureWords, TWIST_WORDS } from './view.ts';

	let {
		admin,
		pub,
		settings,
		act,
		upload,
		enabled,
		seatName
	}: {
		admin: SiAdmin;
		pub: SiPublic;
		settings: SiSettings;
		act: (action: GameAction) => Promise<Json>;
		upload: Upload | undefined;
		enabled: boolean;
		seatName: (id: string | null) => string;
	} = $props();

	const uid = $props.id();
	let seat = $state('');
	let ruling = $state('');
	let reason = $state('');
	let file = $state<File | null>(null);
	let busy = $state(false);
	let note = $state<{ text: string; tone: 'good' | 'bad' } | null>(null);

	const live = $derived(pub.seats.filter((s) => s.status !== 'out'));
	const target = $derived(live.find((s) => s.seat_id === seat) ?? null);
	const twistWords = (k: string) => TWIST_WORDS[k as keyof typeof TWIST_WORDS] ?? k;

	async function run(action: GameAction, done: string) {
		busy = true;
		note = null;
		const r = await act(action);
		if (r != null) note = { text: done, tone: 'good' };
		busy = false;
	}
	async function sendFile() {
		if (!file || !upload || !target) return;
		busy = true;
		note = null;
		const r = await upload('model', file, target.seat_id);
		note = r.ok ? { text: `Uploaded ${file.name} (${kib(file.size)}) for ${target.name}.`, tone: 'good' } : { text: refusalWords(r.error), tone: 'bad' };
		busy = false;
	}
</script>

<section class="admin" aria-label="Organizer">
	<h3>Organizer</h3>
	<div class="cols">
		<div class="block">
			<h4>The ingredient <span class="muted small">hidden from everyone else until the end</span></h4>
			<ol class="kinds">
				{#each admin.ingredient.structures as k, i (i)}<li>{structureWords(k, pub.card)} <code class="small">{JSON.stringify(k)}</code></li>{/each}
			</ol>
			{#if admin.ingredient.decoys.length}
				<p class="small">Decoys: {admin.ingredient.decoys.map((d) => `${d.feed} copies ${d.source}`).join(', ')}.</p>
			{/if}
			<p class="small">
				{#if admin.twist}Twist: <b>{twistWords(admin.twist.kind)}</b> at step <b class="num">{admin.twist.step}</b> of {pub.market?.steps ?? settings.service_steps}{#if pub.market}; service is at step <b class="num">{pub.market.step}</b>{/if}.{:else}No twist.{/if}
				Signal strength {admin.ingredient.signal}.
			</p>
		</div>
		<div class="block">
			<h4>Checks</h4>
			<dl>
				<div><dt>Scorer</dt><dd class="num">{admin.scorer.busy} busy · {admin.scorer.queued} queued · {admin.scorer.mean_ms.toFixed(0)} ms a check</dd></div>
				<div class={{ bad: !admin.ledger.ok }}><dt>Credits</dt><dd class="num">{admin.ledger.ok ? 'balance' : 'OFF'} · cash sum {credits(admin.ledger.cash_sum)} · net position {admin.ledger.positions_net} · idle {credits(admin.ledger.idle)} · fees {credits(admin.ledger.fees)}</dd></div>
				<div class={{ bad: !admin.crowd_ledger.ok }}><dt>Crowd chips</dt><dd class="num">{admin.crowd_ledger.ok ? 'balance' : 'OFF'} · {admin.crowd_ledger.balances} held · {admin.crowd_ledger.pool} in the pool · {admin.crowd_ledger.house} house · {admin.crowd_ledger.total} total</dd></div>
				<div><dt>Timing</dt><dd class="num">{pub.clock.label} · model calls within {settings.deadline_ms} ms, a check's calls within {settings.deadline_ms / 5} ms</dd></div>
			</dl>
		</div>
	</div>

	<div class="cols">
		<div class="block">
			<h4>The match</h4>
			<div class="row">
				<button disabled={!enabled || busy || pub.clock.phase !== 'training'} onclick={() => run({ type: 'end_training' }, 'Training ends now: the buzzer comes after the last tasting.')}>End training now</button>
			</div>
			<label for="{uid}-ruling" class="small">Ruling, shown to everyone</label>
			<div class="row">
				<input id="{uid}-ruling" type="text" maxlength="280" bind:value={ruling} placeholder="Upload #31 came after the buzzer; refused." disabled={!enabled} />
				<button disabled={!enabled || busy || !ruling.trim()} onclick={() => run({ type: 'ruling', text: ruling.trim(), ...(seat ? { seat_id: seat } : {}) }, 'Ruling posted.').then(() => (ruling = ''))}>Post</button>
			</div>
		</div>
		<div class="block">
			<h4>For a kitchen</h4>
			<div class="row">
				<label for="{uid}-seat" class="small">Kitchen</label>
				<select id="{uid}-seat" bind:value={seat} disabled={!enabled}>
					<option value="">Pick one</option>
					{#each live as s (s.seat_id)}<option value={s.seat_id}>{s.name}</option>{/each}
				</select>
			</div>
			<div class="row">
				<button disabled={!enabled || busy || !target || pub.clock.phase !== 'service'} onclick={() => run({ type: 'pit_stop', seat_id: seat }, `Pit stop called for ${seatName(seat)}.`)}>Pit stop</button>
				<button disabled={!enabled || busy || !target?.pit} onclick={() => run({ type: 'pit_return', seat_id: seat }, `${seatName(seat)} returns.`)}>Return</button>
			</div>
			<div class="row">
				<input type="file" accept=".onnx" disabled={!enabled || !target} onchange={(e) => (file = e.currentTarget.files?.[0] ?? null)} />
				<button disabled={!enabled || busy || !file || !target || !upload} onclick={sendFile}>Upload for {target?.name ?? 'the kitchen'}</button>
			</div>
			<div class="row">
				<input type="text" maxlength="200" bind:value={reason} placeholder="Reason" disabled={!enabled || !target} />
				<button class="danger" disabled={!enabled || busy || !target || !reason.trim()} onclick={() => run({ type: 'disqualify', seat_id: seat, reason: reason.trim() }, `${seatName(seat)} is disqualified.`)}>Disqualify</button>
			</div>
		</div>
	</div>
	{#if note}<p class={['note', note.tone]} role="status">{note.text}</p>{/if}
</section>

<style>
	.admin {
		display: grid;
		gap: 0.8rem;
		container: siadmin / inline-size;
	}
	h3 {
		margin: 0;
	}
	.cols {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.8rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.45rem;
		padding: 0.75rem 0.85rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	h4 {
		margin: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: baseline;
	}
	.block p {
		margin: 0;
	}
	.kinds {
		margin: 0;
		padding-left: 1.2rem;
		display: grid;
		gap: 0.2rem;
	}
	.kinds code {
		display: block;
		color: var(--text-3);
		overflow-wrap: anywhere;
	}
	dl {
		margin: 0;
		display: grid;
		gap: 0.35rem;
	}
	dt {
		font-size: 0.7rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-size: 0.88rem;
	}
	.bad dd {
		color: var(--bad);
		font-weight: 800;
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.45rem;
		align-items: center;
	}
	.row input[type='text'] {
		flex: 1;
		min-width: 10rem;
	}
	.note {
		margin: 0;
		padding: 0.45rem 0.65rem;
		border-radius: var(--radius-sm);
	}
	.note.good {
		background: var(--good-bg);
		color: var(--good);
	}
	.note.bad {
		background: var(--bad-bg);
		color: var(--bad);
	}
	@container siadmin (max-width: 760px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
