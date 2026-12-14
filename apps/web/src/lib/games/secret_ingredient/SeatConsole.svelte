<script lang="ts">
	// A seat's working console. In training: the upload control (pick or drop a file), the wait
	// until the next upload is allowed, each upload's result with the reason a failed one failed
	// and its profit on every slice, which upload is current, and the files to train on. In
	// service: Pit stop with the window's countdown and what a stop costs; during the stop the
	// service tape, the upload control and Return; and the last observation and action.
	import { act as sendAct, describeFailure, mediaUrl } from '../../api/client.ts';
	import { seatFor } from '../../credentials.ts';
	import type { GameAction, Json } from '../../api/types.ts';
	import { countdownText, showClock } from '../../show/format.ts';
	import type { Upload } from '../act.ts';
	import type { SeatMine, SeatView, SiPublic, SiSettings } from './types.ts';
	import Ticking from './Ticking.svelte';
	import {
		kib,
		myUploads,
		OBSERVATION,
		pitPreview,
		refusalWords,
		returnProblem,
		shapeWords,
		short,
		signedCredits,
		uploadGate,
		valText
	} from './view.ts';

	let {
		mine,
		seat,
		pub,
		settings,
		matchId,
		act,
		upload,
		enabled,
		rate,
		events
	}: {
		mine: SeatMine;
		seat: SeatView | null;
		pub: SiPublic;
		settings: SiSettings;
		matchId: string;
		act: (action: GameAction) => Promise<Json>;
		upload: Upload | undefined;
		/** False during a replay or outside a running stage. */
		enabled: boolean;
		rate: number;
		events: { kind: string; seat_id: string | null; data: Json | null }[];
	} = $props();

	const uid = $props.id();
	const gate = $derived(uploadGate(pub, seat, mine, settings));
	const pit = $derived(pitPreview(pub, seat, settings));
	const step = $derived(pub.market?.step ?? 0);
	const back = $derived(returnProblem(seat, mine, step));
	const list = $derived(myUploads(mine, seat, pub.clock.phase === 'over'));
	const service = $derived(pub.clock.phase === 'service' || pub.clock.phase === 'over' || pub.clock.phase === 'buzzer');
	const card = $derived(pub.card);
	/** This seat's tape: the one its last pit stop published. */
	const tape = $derived.by(() => {
		for (let i = events.length - 1; i >= 0; i--) {
			const e = events[i];
			const d = (e.data ?? {}) as { seat_id?: string; tape?: string };
			if (e.kind === 'pit_called' && (d.seat_id ?? e.seat_id) === seat?.seat_id && d.tape) return d.tape;
		}
		return null;
	});
	const otherTapes = $derived(pub.pit.tapes.filter((t) => t.name !== tape));
	const maxSlice = $derived(Math.max(1, ...mine.uploads.flatMap((u) => u.slices.map((x) => Math.abs(x)))));

	let file = $state<File | null>(null);
	let dragging = $state(false);
	let busy = $state(false);
	let note = $state<{ text: string; tone: 'good' | 'bad' } | null>(null);
	let input: HTMLInputElement | undefined = $state();
	/** The upload this page last sent: once its check is done the note says how it went. */
	let sentId = $state<number | null>(null);
	const shown = $derived.by(() => {
		const u = sentId == null ? null : list.find((x) => x.upload_id === sentId);
		if (!u || u.status === 'pending') return note;
		if (u.status === 'failed') return { text: `Upload #${u.upload_id} ${u.words}.${u.detail ? ` ${u.detail}` : ''}`, tone: 'bad' as const };
		if (u.in_pit) return { text: `Upload #${u.upload_id} passed. It takes over when your stop ends, or at once if you press Return now.`, tone: 'good' as const };
		return { text: `Upload #${u.upload_id} passed${u.val != null ? `: ${valText(u.val)} a slice so far` : '; it is scored at the next tasting'}.${u.current ? ' It is your current model.' : ''}`, tone: 'good' as const };
	});

	function choose(f: File | null | undefined) {
		file = f ?? null;
		note = null;
		if (f && f.size > settings.max_model_bytes) note = { text: `${f.name} is ${kib(f.size)}: over the ${kib(settings.max_model_bytes)} cap, so the check will fail it.`, tone: 'bad' };
	}

	async function send() {
		if (!file || !upload || gate.why) return;
		busy = true;
		note = null;
		sentId = null;
		const r = await upload('model', file);
		if (r.ok) {
			const res = (r.result ?? {}) as { upload_id?: number };
			sentId = res.upload_id ?? null;
			note = { text: `Upload #${res.upload_id ?? '?'} received (${kib(file.size)}). It is being checked; its score comes with the tastings.`, tone: 'good' };
			file = null;
			if (input) input.value = '';
		} else note = { text: refusalWords(r.error), tone: 'bad' };
		busy = false;
	}

	async function run(action: GameAction, done: (r: Record<string, unknown>) => string) {
		busy = true;
		note = null;
		sentId = null;
		// With the seat's own token the refusal is said here in plain words; otherwise (an organizer
		// looking at a seat) `act` reports it.
		const held = seatFor(matchId);
		let r: Record<string, unknown> | null = null;
		if (held && held.seat_id === seat?.seat_id) {
			try {
				r = (await sendAct(matchId, action, held.token)) as Record<string, unknown> | null;
			} catch (e) {
				note = { text: refusalWords(describeFailure(e)), tone: 'bad' };
			}
		} else r = (await act(action)) as Record<string, unknown> | null;
		if (r) note = { text: done(r), tone: 'good' };
		busy = false;
	}
	const pitStop = () => run({ type: 'pit_stop' }, (r) => `Pit stop booked: dark from step ${r.start_step} to ${r.end_step}. The tape is ${r.tape}.`);
	const comeBack = () => run({ type: 'pit_return' }, (r) => `Back on #${r.upload_id} from step ${r.at_step}.`);

	function ondrop(e: DragEvent) {
		e.preventDefault();
		dragging = false;
		if (!enabled) return;
		choose(e.dataTransfer?.files?.[0]);
	}
	const statusWord: Record<string, string> = { cooking: 'cooking', locked: 'locked', trading: 'trading', pit: 'in the pit', dark: 'dark', out: 'out', winner: 'winner' };
</script>

<section class="console" aria-label="Your kitchen">
	<header>
		<h3>{seat?.name ?? 'Your kitchen'}</h3>
		{#if seat}
			<!-- Once the match is over a seat's last state ("trading") would read as live. -->
			{@const st = pub.clock.phase === 'over' && seat.status !== 'winner' && seat.status !== 'out' ? 'finished' : seat.status}
			<span class={['st', st]}>{statusWord[st] ?? st}</span>
			<span class="facts num">
				rank {seat.rank}
				{#if service}· profit {signedCredits(seat.profit)} · locked val {valText(seat.locked?.val)}{:else}· val {valText(seat.current?.val)} · best {valText(seat.best_val)}{/if}
			</span>
		{/if}
	</header>

	{#if pub.clock.phase === 'service'}
		<div class={['block', 'pit', { instop: !!seat?.pit }]}>
			{#if seat?.pit}
				<h4>In the pit <span class="cd">ends in <b><Ticking ms={Math.max(0, seat.pit.end_step - Math.max(step, seat.pit.start_step - 1) - 1) * settings.step_ms} {rate} running={enabled} /></b></span></h4>
				<p>
					Your position is being closed at the touch and your model is not called until step <b class="num">{seat.pit.end_step}</b>. Retrain on the tape and upload: when the stop ends, the latest file that passed takes over with fresh state; without one, your locked model #{seat.locked?.upload_id} resumes.
				</p>
				<div class="row">
					{#if tape}<a class="button" href={mediaUrl(matchId, tape)} download>Download the service tape ({tape})</a>{/if}
					<button class="primary" disabled={!enabled || !!back || busy} onclick={comeBack}>Return now</button>
				</div>
				{#if back}<p class="why">{back}</p>{/if}
			{:else}
				<h4>
					Pit stop
					{#if pit.closesInMs != null}<span class="cd">window closes in <b><Ticking ms={pit.closesInMs} {rate} running={enabled} /></b></span>
					{:else if pit.opensInMs != null}<span class="cd">window opens in <b><Ticking ms={pit.opensInMs} {rate} running={enabled} /></b></span>{/if}
				</h4>
				{#if (seat?.stops_left ?? 0) === 0 && settings.pit_stops > 0}
					<!-- Spent: what a stop would cost no longer matters. -->
					<p class="small muted">You have used your {settings.pit_stops === 1 ? 'pit stop' : `${settings.pit_stops} pit stops`}.</p>
				{:else}
				<div class="row">
					<button class="primary big" disabled={!enabled || !!pit.why || busy} onclick={pitStop}>{busy ? 'Calling…' : 'Pit stop'}</button>
					<span class="small">{seat?.stops_left ?? 0} of {settings.pit_stops} left</span>
				</div>
				<p class="cost">
					A stop takes you out for <b class="num">{countdownText(pit.ms)}</b> ({pit.steps.toLocaleString('en-US')} steps). Your position{pit.position ? ` of ${pit.position > 0 ? '+' : '−'}${Math.abs(pit.position)}` : ''} is closed at the touch, paying the spread, and you pay the idle fee of
					<b class="num">{settings.idle_fee}</b> a minute while flat: about <b class="num">{signedCredits(-pit.idleCost)}</b> for the stop. You get every service row so far as a tape to retrain on.
				</p>
				{#if pit.why && enabled}<p class="why">{pit.why}</p>{/if}
				{/if}
			{/if}
		</div>
	{/if}

	{#if !service || seat?.pit}
		<div class="block up">
			<h4>
				{seat?.pit ? 'Upload a retrained file' : 'Upload a model'}
				<span class="cd">
					{#if gate.why == null && gate.waitMs > 0}next upload in <b><Ticking ms={gate.waitMs} {rate} running={enabled} /></b>{:else if gate.why == null}ready{/if}
					· {gate.left} of {settings.max_uploads} left
				</span>
			</h4>
			<label
				class={['drop', { dragging, has: !!file, off: !enabled || !!gate.why }]}
				for="{uid}-file"
				ondragover={(e) => {
					e.preventDefault();
					dragging = true;
				}}
				ondragleave={() => (dragging = false)}
				{ondrop}
			>
				<input id="{uid}-file" bind:this={input} type="file" accept=".onnx" disabled={!enabled} onchange={(e) => choose(e.currentTarget.files?.[0])} />
				{#if file}
					<b>{file.name}</b><span class="num">{kib(file.size)}</span>
				{:else}
					<b>Drop an ONNX file here</b><span>or pick one · at most {kib(settings.max_model_bytes)} · layout si/1 · every call under {settings.deadline_ms / 5} ms</span>
				{/if}
			</label>
			<div class="row">
				<button class="primary" disabled={!enabled || !file || !!gate.why || gate.waitMs > 0 || busy || !upload} onclick={send}>{busy ? 'Uploading…' : 'Upload'}</button>
				<span class="small muted">One every {settings.upload_gap_ms / 1000} s; failed ones count.</span>
			</div>
			{#if gate.why && enabled}<p class="why">{gate.why}</p>{/if}
			{#if !upload && enabled}<p class="why">This page cannot upload for you: open your seat's own page.</p>{/if}
		</div>
	{/if}
	{#if shown}<p class={['note', shown.tone]} role="status">{shown.text}</p>{/if}

	<div class="block files">
		<h4>Files</h4>
		<ul>
			{#each card?.files ?? [] as f (f.name)}
				<li><a href={mediaUrl(matchId, f.name)} download>{f.name}</a> <span class="num muted">{kib(f.bytes)}</span></li>
			{/each}
			<li><a href={mediaUrl(matchId, 'si-card.json')} download>si-card.json</a> <span class="muted">the card</span></li>
			{#if tape}<li><a href={mediaUrl(matchId, tape)} download>{tape}</a> <span class="muted">your stop's service tape</span></li>{/if}
			{#each otherTapes as t (t.name)}<li><a href={mediaUrl(matchId, t.name)} download>{t.name}</a> <span class="muted">a rival's stop, step {t.step}</span></li>{/each}
			{#if pub.clock.phase === 'over'}
				<li><a href={mediaUrl(matchId, 'si-validation.csv')} download>si-validation.csv</a> <span class="muted">every slice, opened</span></li>
				<li><a href={mediaUrl(matchId, 'si-service.csv')} download>si-service.csv</a> <span class="muted">the whole service path</span></li>
			{/if}
		</ul>
		{#if pub.clock.phase !== 'over'}<p class="small muted">The validation slices stay hidden until the end: you see your profit on each, below.</p>{/if}
	</div>

	<div class="block uploads">
		<h4>Your uploads <span class="cd num">{mine.uploads.length}</span></h4>
		{#if list.length}
			<div class="tablewrap">
				<table>
					<thead><tr><th>#</th><th>File</th><th class="r">Size</th><th>At</th><th>Result</th><th class="r">Val</th><th>Per slice</th></tr></thead>
					<tbody>
						{#each list as u (u.upload_id)}
							<tr class={[u.status, { current: u.current }]}>
								<td class="num"><b>#{u.upload_id}</b></td>
								<td class="fn" title="{u.filename} · {u.digest}">
									{u.filename || short(u.digest)}
									{#if u.current}<span class="tag cur">{service ? 'running' : 'current'}</span>{/if}
									{#if u.locked}<span class="tag lock">locked</span>{/if}
									{#if u.in_pit}<span class="tag pitu">pit</span>{/if}
								</td>
								<td class="r num nw">{kib(u.bytes)}</td>
								<td class="num nw">{showClock(u.at_ms)}</td>
								<td class="res">
									<span class={['w', u.status]}>{u.words}</span>
									{#if u.status === 'failed' && u.detail}<small class="detail">{u.detail}</small>{:else if u.shape}<small>{shapeWords(u.shape)}</small>{/if}
								</td>
								<td class={['r', 'num', 'nw', { neg: (u.val ?? 0) < 0 }]}>{valText(u.val)}</td>
								<td class="slices">
									{#if u.slices.length}
										<span class="bars" title={u.slices.map((x, i) => `slice ${i + 1}: ${valText(x)}`).join('\n')}>
											{#each u.slices as x, i (i)}<i class={{ neg: x < 0 }} style:height="{Math.max(6, (Math.abs(x) / maxSlice) * 100)}%"></i>{/each}
										</span>
									{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{:else}
			<p class="small muted">No uploads yet.{pub.clock.phase === 'training' ? ' Drop your first model above.' : ''}</p>
		{/if}
	</div>

	{#if service}
		<div class="block last">
			<h4>Your model's last call</h4>
			{#if mine.last}
				<p class="act num">
					target <b>{mine.last.action[0].toFixed(3)}</b> · urgency <b>{mine.last.action[1].toFixed(3)}</b> ·
					<span class={['callst', mine.last.status]}>{mine.last.status === 'ok' ? `answered inside ${settings.deadline_ms} ms` : mine.last.status}</span>
					{#if seat}· faults: {seat.faults.late} late, {seat.faults.invalid} invalid, {seat.faults.failed} failed{/if}
				</p>
				<ol class="obs">
					{#each mine.last.observation as v, i (i)}<li><span>{OBSERVATION[i] ?? `input ${i}`}</span><b class="num">{v.toFixed(3)}</b></li>{/each}
				</ol>
			{:else}
				<p class="small muted">{seat?.pit ? 'Not called during the stop.' : 'Your model has not been called yet.'}</p>
			{/if}
			{#if mine.orders.length}
				<p class="small">Working: {#each mine.orders as o (o.id)}<span class="num">{o.side} {o.size} @ {o.price.toFixed(2)} </span>{/each}</p>
			{/if}
		</div>
	{/if}
</section>

<style>
	.console {
		min-width: 0;
		display: grid;
		gap: 0.9rem;
		container: siconsole / inline-size;
	}
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.6rem;
	}
	h3 {
		margin: 0;
		font-size: 1.2rem;
	}
	.st {
		padding: 0.05rem 0.5rem;
		border-radius: 999px;
		font-size: 0.75rem;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		background: var(--surface-3);
	}
	.st.pit,
	.st.locked {
		background: var(--gold);
		color: var(--gold-ink);
	}
	.st.dark,
	.st.out {
		background: var(--bad-bg);
		color: var(--bad);
	}
	.st.winner {
		background: var(--gold);
		color: var(--gold-ink);
	}
	.facts {
		color: var(--text-2);
		font-size: 0.9rem;
	}
	.block {
		display: grid;
		gap: 0.5rem;
		padding: 0.8rem 0.9rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	h4 {
		margin: 0;
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.6rem;
		font-size: 1rem;
	}
	.cd {
		font-size: 0.85rem;
		font-weight: 600;
		color: var(--text-2);
	}
	.cd b {
		font-size: 1rem;
		color: var(--text);
	}
	.pit {
		border-color: color-mix(in srgb, var(--gold) 45%, var(--border));
	}
	.pit.instop {
		background: color-mix(in srgb, var(--gold) 10%, var(--surface-2));
	}
	.pit p,
	.cost {
		margin: 0;
		font-size: 0.9rem;
		color: var(--text-2);
		max-width: 60rem;
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.6rem;
	}
	/* A long button (the tape's name) wraps on a phone instead of widening the page. */
	.row > :global(*) {
		max-width: 100%;
		white-space: normal;
		overflow-wrap: anywhere;
	}
	.detail {
		overflow-wrap: anywhere;
	}
	button.big {
		font-size: 1.05rem;
		padding: 0.55rem 1.4rem;
	}
	.drop {
		position: relative;
		display: grid;
		gap: 0.15rem;
		justify-items: center;
		text-align: center;
		padding: 1rem;
		border-radius: var(--radius);
		border: 2px dashed var(--border);
		background: var(--surface);
		cursor: pointer;
		color: var(--text-2);
		font-size: 0.85rem;
	}
	.drop b {
		color: var(--text);
		font-size: 0.95rem;
		word-break: break-all;
	}
	.drop.dragging {
		border-color: var(--accent);
		background: color-mix(in srgb, var(--accent) 10%, var(--surface));
	}
	.drop.has {
		border-style: solid;
		border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
	}
	.drop.off {
		opacity: 0.65;
	}
	.drop input {
		position: absolute;
		width: 1px;
		height: 1px;
		opacity: 0;
	}
	.why {
		margin: 0;
		font-size: 0.88rem;
		color: var(--warn);
	}
	.note {
		margin: 0;
		padding: 0.5rem 0.7rem;
		border-radius: var(--radius-sm);
		font-size: 0.9rem;
	}
	.note.good {
		background: var(--good-bg);
		color: var(--good);
	}
	.note.bad {
		background: var(--bad-bg);
		color: var(--bad);
	}
	.files ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem 1.2rem;
		font-size: 0.9rem;
	}
	.files p {
		margin: 0;
	}
	.tablewrap {
		overflow-x: auto;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.86rem;
	}
	th {
		text-align: left;
		font-size: 0.7rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
		padding: 0.2rem 0.4rem;
	}
	td {
		padding: 0.3rem 0.4rem;
		border-top: 1px solid var(--border);
		vertical-align: top;
	}
	.r {
		text-align: right;
	}
	.nw {
		white-space: nowrap;
	}
	tr.current td {
		background: color-mix(in srgb, var(--accent) 9%, transparent);
	}
	.fn {
		max-width: 14rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.tag {
		margin-left: 0.3rem;
		padding: 0 0.35rem;
		border-radius: 0.25rem;
		font-size: 0.68rem;
		font-weight: 800;
		text-transform: uppercase;
	}
	.tag.cur {
		background: var(--accent);
		color: var(--accent-ink);
	}
	.tag.lock {
		background: var(--gold);
		color: var(--gold-ink);
	}
	.tag.pitu {
		background: var(--surface-3);
	}
	.res {
		display: grid;
		min-width: 12rem;
	}
	.res small {
		color: var(--text-3);
	}
	.res .detail {
		color: var(--bad);
		overflow-wrap: anywhere;
	}
	.w.failed {
		color: var(--bad);
		font-weight: 700;
	}
	.w.pending {
		color: var(--accent);
	}
	.neg {
		color: var(--down);
	}
	.bars {
		display: inline-flex;
		align-items: flex-end;
		gap: 2px;
		height: 1.5rem;
	}
	.bars i {
		width: 5px;
		background: var(--up);
		border-radius: 1px;
	}
	.bars i.neg {
		background: var(--down);
	}
	.act {
		margin: 0;
		font-size: 0.9rem;
	}
	.callst.late,
	.callst.invalid,
	.callst.failed {
		color: var(--bad);
		font-weight: 700;
	}
	.obs {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(8.5rem, 1fr));
		gap: 0.2rem 0.8rem;
		font-size: 0.8rem;
	}
	.obs li {
		display: flex;
		justify-content: space-between;
		gap: 0.4rem;
		color: var(--text-2);
	}
	/* On a phone each upload becomes a small card: a seven-column table cannot fit, and a
	   scrolled one hides the result, which is the part that matters. */
	@container siconsole (max-width: 520px) {
		table,
		tbody {
			display: block;
		}
		thead {
			display: none;
		}
		tr {
			display: grid;
			grid-template-columns: auto minmax(0, 1fr) auto auto;
			grid-template-areas: 'id fn size at' 'res res res res' 'val val slices slices';
			column-gap: 0.5rem;
			padding: 0.4rem 0.2rem;
			border-top: 1px solid var(--border);
		}
		tr.current {
			background: color-mix(in srgb, var(--accent) 9%, transparent);
		}
		tr.current td {
			background: none;
		}
		td {
			border: 0;
			padding: 0.05rem 0.2rem;
			min-width: 0;
		}
		td:nth-child(1) {
			grid-area: id;
		}
		td:nth-child(2) {
			grid-area: fn;
		}
		td:nth-child(3) {
			grid-area: size;
		}
		td:nth-child(4) {
			grid-area: at;
		}
		td:nth-child(5) {
			grid-area: res;
		}
		td:nth-child(6) {
			grid-area: val;
			text-align: left;
		}
		td:nth-child(7) {
			grid-area: slices;
			justify-self: end;
		}
		.fn {
			max-width: none;
		}
	}
</style>
