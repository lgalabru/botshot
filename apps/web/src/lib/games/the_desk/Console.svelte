<script lang="ts">
	// A seat's console: the desk played live by a person. Take, hold and release the desk; pick a
	// market, pair or sector, then a role button that shows its fee and hires at once at the
	// chosen amount; fund, withdraw, move and recall on each agent row, recall in one click; a
	// radio note sent with every order. A button whose order would fail is disabled and says why
	// in the game's own words; a refusal shows next to the control that sent it. Beside it: the
	// scout's reports and what is coming, rivals, and what each order cost. While the desk is the
	// person's, the console keeps it with `hold_desk` every 10 s while the page is visible.
	import { onDestroy } from 'svelte';
	import type { DocEvent, GameAction, Json } from '../../api/types.ts';
	import TickNumber from '../../show/TickNumber.svelte';
	import { showClock } from '../../show/format.ts';
	import Coming from './Coming.svelte';
	import Markets from './Markets.svelte';
	import type { AgentView, DeskMine, DeskPublic, DeskSettings, Role } from './types.ts';
	import {
		agentRows,
		capitalChoices,
		comingRows,
		costRows,
		credits,
		deskColor,
		hireProblem,
		kilo,
		moveProblem,
		moveTargets,
		ordinal,
		readRefusal,
		recallProblem,
		refusals,
		ROLE_HINT,
		ROLE_SHORT,
		ROLE_WORDS,
		rolesFor,
		secs,
		signedCredits,
		targetKind,
		wagesPerMin,
		withdrawProblem,
		fundProblem,
		type DeskState,
		type Problem
	} from './view.ts';

	let {
		pub,
		mine,
		events,
		series,
		now,
		settings,
		act,
		enabled
	}: {
		pub: DeskPublic;
		mine: DeskMine;
		events: DocEvent[];
		series: Record<string, Json[]>;
		now: number;
		settings: DeskSettings;
		act: (action: GameAction, options?: { onError?: (text: string) => void }) => Promise<Json>;
		/** False in a replay or outside a running stage. */
		enabled: boolean;
	} = $props();

	const uid = $props.id();
	const desk = $derived(pub.desks.find((d) => d.desk === mine.desk)!);
	const over = $derived(pub.clock.phase === 'over');
	const live = $derived(mine.control === 'console');
	const deskState = $derived<DeskState>({ phase: pub.clock.phase, desk, markets: pub.markets, fees: pub.fees, settings });
	const amounts = $derived(capitalChoices(settings));

	let target = $state<string | null>(null);
	let amount = $state(10000);
	let custom = $state('');
	let note = $state('');
	let busy = $state<string | null>(null);
	let hireError = $state<string | null>(null);
	let hireDone = $state<string | null>(null);
	let rowError = $state<Record<string, string>>({});
	let deskError = $state<string | null>(null);

	const size = $derived.by(() => {
		const n = Number(custom.replace(/[,_\s]/g, ''));
		return custom.trim() && Number.isFinite(n) ? Math.round(n) : amount;
	});
	const kind = $derived(target ? targetKind(target) : null);
	const roles = $derived<Role[]>(kind ? rolesFor(kind) : ['maker', 'trend', 'arb', 'scout']);
	const rows = $derived(agentRows(desk, now, moveTargets(events), over).rows);
	const coming = $derived(comingRows(pub.upcoming, mine.scout_reports, now));
	const rivals = $derived(pub.desks.filter((d) => d.desk !== desk.desk).sort((a, b) => b.worth - a.worth));
	const costs = $derived(costRows(events, desk.desk, 8));
	const refused = $derived(refusals(events, 2));
	const wages = $derived(wagesPerMin(desk, settings.tempo));
	const lastReport = $derived(mine.scout_reports.at(-1) ?? null);

	const why = (p: Problem | null) => (p ? `${p.text} (${p.code})` : undefined);
	const withNote = (a: GameAction): GameAction => (note.trim() ? { ...a, note: note.trim().slice(0, 80) } : a);

	async function send(key: string, action: GameAction, onError: (text: string) => void): Promise<Json> {
		busy = key;
		try {
			return await act(action, { onError });
		} finally {
			busy = null;
		}
	}

	async function control(type: 'take_desk' | 'release_desk') {
		deskError = null;
		await send(type, { type }, (t) => (deskError = readRefusal(t).text));
	}

	async function hire(role: Role) {
		if (!target) return;
		hireError = null;
		hireDone = null;
		const capital = role === 'scout' ? 0 : size;
		const r = await send(`hire-${role}`, withNote({ type: 'hire', role, target, capital }), (t) => {
			const p = readRefusal(t);
			hireError = `Hire refused: ${p.text}.`;
		});
		const o = (r ?? {}) as Record<string, unknown>;
		if (typeof o.agent_id === 'string') {
			hireDone = `Hired ${o.agent_id}: ${ROLE_WORDS[role].toLowerCase()} on ${target}${capital ? ` with ${credits(capital)}` : ''} · fee ${credits(Number(o.fee ?? 0))}`;
			note = '';
		}
	}

	async function onAgent(a: AgentView, op: 'fund' | 'withdraw' | 'move' | 'recall') {
		const action = withNote(
			op === 'recall' ? { type: 'recall', agent_id: a.agent_id } : op === 'move' ? { type: 'move', agent_id: a.agent_id, target: target! } : { type: op, agent_id: a.agent_id, amount: size }
		);
		const next = { ...rowError };
		delete next[a.agent_id];
		rowError = next;
		const r = await send(`${op}-${a.agent_id}`, action, (t) => {
			const p = readRefusal(t);
			rowError = { ...rowError, [a.agent_id]: `${op[0].toUpperCase()}${op.slice(1)} refused: ${p.text}.` };
		});
		if (r != null) note = '';
	}

	// Keep the desk while the console is open and visible: the game gives it back to the house
	// after `console_idle_s` without a word from the seat.
	let timer: ReturnType<typeof setInterval> | null = null;
	$effect(() => {
		const keep = live && enabled && !over;
		if (timer) clearInterval(timer);
		timer = null;
		if (!keep) return;
		timer = setInterval(() => {
			if (typeof document === 'undefined' || document.visibilityState === 'visible') void act({ type: 'hold_desk' }, { onError: () => {} });
		}, 10_000);
	});
	onDestroy(() => {
		if (timer) clearInterval(timer);
	});
</script>

<section class={['console', { live }]} style:--c={deskColor(desk.desk)} aria-label="Your desk's console">
	<header class="bar">
		<span class="letter">{desk.desk}</span>
		<div class="title">
			<div class="kick">Your desk · {desk.name}</div>
			<div class="ctl">
				{#if live}<span class="on">● LIVE</span> you run the desk{:else}<span class="off">HOUSE</span> your desk head runs it{/if}
			</div>
		</div>
		<div class="take">
			{#if live}
				<button type="button" disabled={!enabled || busy != null} onclick={() => control('release_desk')} title="Give the desk back to your house desk head">Release desk</button>
			{:else}
				<button type="button" class="primary" disabled={!enabled || over || busy != null} onclick={() => control('take_desk')} title="Take over from your house desk head: any order also does">Take the desk</button>
			{/if}
		</div>
		<dl class="facts">
			<div><dt>Worth</dt><dd class="num big"><TickNumber value={desk.worth} format={credits} /></dd></div>
			<div><dt>Rank</dt><dd class="num">{ordinal(desk.rank)}</dd></div>
			<div><dt>Treasury</dt><dd class={['num', { neg: desk.treasury < 0 }]}>{credits(desk.treasury)}</dd></div>
			<div><dt>Wages</dt><dd class="num">{credits(wages)}/min</dd></div>
			<div><dt>{pub.clock.phase === 'setup' ? 'Trading in' : 'Left'}</dt><dd class="num">{pub.clock.ends_in_ms == null ? '—' : secs(pub.clock.ends_in_ms)}</dd></div>
		</dl>
		{#if deskError}<p class="err wide" role="alert">{deskError}</p>{/if}
		{#if desk.arrears}<p class="err wide" role="alert">In arrears: hiring, funding and moving are refused until the treasury is above zero. Withdraw or recall.</p>{/if}
	</header>

	<div class="grid">
		<div class="left">
			<div class="pickhead">
				<h4>1 · Pick a market, a pair or a sector</h4>
				<span class="hint">{target ? `Picked ${target}` : 'Tap a tile; a pair bar for an arb; a sector name for a scout'}</span>
			</div>
			<Markets columns={6} markets={pub.markets} upcoming={pub.upcoming} {series} {now} {over} picked={target} mine={desk.desk} onpick={(t) => { target = t === target ? null : t; hireError = null; hireDone = null; }} />

			<div class="hire">
				<div class="amount" role="group" aria-labelledby="{uid}-amt">
					<span id="{uid}-amt" class="lbl">2 · Amount</span>
					{#each amounts as v (v)}
						<button type="button" class={['chip', { on: !custom.trim() && amount === v }]} aria-pressed={!custom.trim() && amount === v} onclick={() => { amount = v; custom = ''; }}>{kilo(v)}</button>
					{/each}
					<input class="custom" inputmode="numeric" placeholder="other" bind:value={custom} aria-label="Another amount" />
				</div>
				<div class="roles" role="group" aria-label="3 · Hire">
					<span class="lbl">3 · Hire{target ? ` on ${target}` : ''}</span>
					{#each roles as role (role)}
						{@const p = target ? hireProblem(deskState, role, target, size) : { code: 'no_target', text: 'Pick a market, a pair or a sector first' }}
						<button
							type="button"
							class={['role', role]}
							disabled={!enabled || p != null || busy != null}
							title={why(p) ?? `${ROLE_HINT[role]}. Wage ${pub.wages[role]}/min at tempo 1.`}
							onclick={() => hire(role)}
						>
							<b>{ROLE_WORDS[role]}</b>
							<small class="num">fee {credits(pub.fees.hire)}{role !== 'scout' ? ` · ${kilo(size)}` : ''}</small>
							{#if p && target}<em class="why">{p.text}</em>{/if}
						</button>
					{/each}
				</div>
				<label class="note">
					<span class="lbl">Radio note</span>
					<input bind:value={note} maxlength="80" placeholder="Goes out with your next order" />
				</label>
				{#if hireError}<p class="err" role="alert">{hireError}</p>{:else if hireDone}<p class="ok" role="status">{hireDone}</p>{/if}
			</div>
		</div>

		<div class="right">
			<section class="block agents" aria-label="Your agents">
				<h4>Your agents <span class="sub">{rows.filter((r) => !r.gone).length}/{settings.max_agents} · amount {kilo(size)}{target ? ` · move to ${target}` : ''}</span></h4>
				<ul>
					{#each rows as a (a.agent_id)}
						{@const fp = fundProblem(deskState, a, size)}
						{@const wp = withdrawProblem(deskState, a, size, mine.free[a.agent_id])}
						{@const mp = target ? moveProblem(deskState, a, target) : { code: 'no_target', text: 'Pick where to move it first' }}
						{@const rp = recallProblem(deskState, a)}
						<li class={['row', a.status, { gone: a.gone }]}>
							<span class={['role', a.role]}>{ROLE_SHORT[a.role]}</span>
							<span class="id">{a.agent_id}</span>
							<span class="tgt">{a.target}{#if a.to}<span class="to"> → {a.to}</span>{/if}</span>
							<span class="cap num">{a.role === 'scout' ? '' : kilo(a.capital)}</span>
							<span class={['pnl', 'num', a.pnl > 0 ? 'up' : a.pnl < 0 ? 'down' : '']}>{signedCredits(a.pnl)}</span>
							<span class="btns">
								{#if a.gone}
									<span class="state">{a.gone_why === 'recall' ? 'recalled' : (a.gone_why ?? 'gone').replace('_', ' ')}</span>
								{:else if a.status === 'closing'}
									<span class="state">closing…</span>
								{:else}
									{#if a.role !== 'scout'}
										<button type="button" class="mini" disabled={!enabled || fp != null || busy != null} title={why(fp) ?? `Put ${credits(size)} in · fee ${credits(pub.fees.fund)}`} onclick={() => onAgent(a, 'fund')}>+{kilo(size)}</button>
										<button type="button" class="mini" disabled={!enabled || wp != null || busy != null} title={why(wp) ?? `Take ${credits(size)} out · fee ${credits(pub.fees.withdraw)}${mine.free[a.agent_id] != null ? ` · free ${credits(mine.free[a.agent_id])}` : ''}`} onclick={() => onAgent(a, 'withdraw')}>−{kilo(size)}</button>
									{/if}
									<button type="button" class="mini" disabled={!enabled || mp != null || busy != null} title={why(mp) ?? `Move to ${target} · fee ${credits(pub.fees.move)}`} onclick={() => onAgent(a, 'move')}>Move</button>
									<button type="button" class="mini recall" disabled={!enabled || rp != null || busy != null} title={why(rp) ?? `Recall: close and sweep back · fee ${credits(pub.fees.recall)}`} onclick={() => onAgent(a, 'recall')} aria-label="Recall {a.agent_id}">✕ {credits(pub.fees.recall)}</button>
								{/if}
							</span>
							{#if rowError[a.agent_id]}<p class="err rowerr" role="alert">{rowError[a.agent_id]}</p>{/if}
						</li>
					{:else}
						<li class="empty">No agents. Pick a tile, then a role.</li>
					{/each}
				</ul>
			</section>

			<section class="block coming">
				<h4>Coming <span class="sub">{mine.scout_reports.length ? 'your scout reports early, with detail' : 'hire a scout to hear early'}</span></h4>
				<Coming rows={coming} {over} max={5} />
				{#if lastReport}<p class="scout">Scout: {lastReport.kind.replace('_', ' ')} on {lastReport.target}{lastReport.lands_at_ms > now ? ` in ${secs(lastReport.lands_at_ms - now)}` : ' landed'}</p>{/if}
			</section>

			<div class="pair">
				<section class="block">
					<h4>Rivals</h4>
					<ul class="rivals">
						{#each rivals as r (r.desk)}
							{@const working = r.agents.filter((a) => a.status !== 'gone').length}
							<li style:--c={deskColor(r.desk)}>
								<span class="dot">{r.desk}</span>
								<span class="rname">{r.name}</span>
								{#if r.control === 'console'}<span class="on">LIVE</span>{/if}
								<span class="num">{credits(r.worth)}</span>
								<span class="num cnt" title="Agents at work">{working} {working === 1 ? 'agent' : 'agents'}</span>
							</li>
						{/each}
					</ul>
				</section>
				<section class="block">
					<h4>What orders cost <span class="sub">fees {credits(desk.fees_paid)} · wages {credits(desk.wages_paid)}</span></h4>
					<ul class="costs">
						{#each costs as c (c.key)}
							<li><span class="at num">{showClock(c.at_ms)}</span><span class="op">{c.op}</span><span class="what">{c.what}</span><span class="num fee">−{credits(c.fee)}</span></li>
						{:else}
							<li class="empty">No orders yet. Each order costs a fee; agents draw wages.</li>
						{/each}
					</ul>
					{#if refused.length}
						<ul class="refused">
							{#each refused as r (r.key)}<li>{r.text}</li>{/each}
						</ul>
					{/if}
				</section>
			</div>
		</div>
	</div>
</section>

<style>
	.console {
		display: grid;
		gap: 0.6rem;
		padding: 0.7rem;
		border-radius: var(--radius);
		background: var(--stage-bg);
		border: 1px solid var(--stage-line);
		border-top: 4px solid var(--c);
		container: console / inline-size;
	}
	.console.live {
		box-shadow: 0 0 0 2px color-mix(in srgb, var(--down) 55%, transparent);
	}
	.bar {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto auto;
		align-items: center;
		gap: 0.7rem;
		padding: 0.45rem 0.7rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
	}
	.letter {
		display: grid;
		place-items: center;
		width: 2.4rem;
		height: 2.4rem;
		border-radius: 10px;
		background: var(--c);
		color: #0b0e13;
		font-family: var(--display);
		font-weight: 900;
		font-size: 1.4rem;
	}
	.title {
		min-width: 0;
	}
	.kick {
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.ctl {
		font-size: 0.85rem;
	}
	.on {
		color: #fff;
		background: var(--down);
		padding: 0.05rem 0.4rem;
		border-radius: 999px;
		font-weight: 900;
		font-size: 0.72rem;
		letter-spacing: 0.08em;
	}
	.off {
		color: var(--text-2);
		border: 1px solid var(--stage-line);
		padding: 0.05rem 0.4rem;
		border-radius: 999px;
		font-weight: 900;
		font-size: 0.72rem;
		letter-spacing: 0.08em;
	}
	.facts {
		display: flex;
		gap: 1rem;
		margin: 0;
	}
	dt {
		font-size: 0.58rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-3);
		white-space: nowrap;
	}
	dd {
		margin: 0;
		font-weight: 800;
		white-space: nowrap;
	}
	dd.big {
		font-family: var(--display);
		font-size: 1.3rem;
		font-weight: 900;
	}
	dd.neg {
		color: var(--down);
	}
	.wide {
		grid-column: 1 / -1;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr);
		gap: 0.6rem;
		min-width: 0;
	}
	.left,
	.right {
		display: grid;
		align-content: start;
		gap: 0.5rem;
		min-width: 0;
	}
	h4 {
		margin: 0 0 0.25rem;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.sub,
	.hint {
		font-size: 0.68rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
	}
	.pickhead {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 0.5rem;
		flex-wrap: wrap;
	}
	.pickhead h4 {
		margin: 0;
	}
	.left :global(.tile) {
		min-height: 6.4rem;
	}
	.hire {
		display: grid;
		gap: 0.45rem;
		padding: 0.55rem 0.65rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
	}
	.lbl {
		font-size: 0.66rem;
		font-weight: 850;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
		margin-right: 0.3rem;
		white-space: nowrap;
	}
	.amount {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.3rem;
	}
	.chip {
		padding: 0.25rem 0.6rem;
		border-radius: 999px;
		font-weight: 800;
		font-variant-numeric: tabular-nums;
		min-height: 2.2rem;
		min-width: 3rem;
	}
	.chip.on {
		background: var(--desk-accent);
		border-color: var(--desk-accent);
		color: #0b0e13;
	}
	.custom {
		width: 6rem;
	}
	.roles {
		display: flex;
		align-items: stretch;
		flex-wrap: wrap;
		gap: 0.4rem;
	}
	.roles .lbl {
		align-self: center;
		width: 100%;
	}
	button.role {
		display: grid;
		justify-items: start;
		gap: 0.05rem;
		min-width: 8.5rem;
		min-height: 3.1rem;
		padding: 0.35rem 0.7rem;
		border-radius: 10px;
		border-left: 5px solid var(--rc);
		text-align: left;
		flex: 1 1 8.5rem;
	}
	button.role b {
		font-size: 1rem;
	}
	button.role small {
		font-size: 0.7rem;
		color: var(--text-2);
	}
	.why {
		font-style: normal;
		font-size: 0.66rem;
		color: var(--warn);
		line-height: 1.2;
	}
	.maker {
		--rc: #5fc4a8;
	}
	.trend {
		--rc: #f2c037;
	}
	.arb {
		--rc: #7aa7ff;
	}
	.scout {
		--rc: #c9a3ff;
	}
	.note {
		display: flex;
		align-items: center;
		gap: 0.3rem;
	}
	.note input {
		flex: 1;
		min-width: 0;
	}
	.err {
		margin: 0;
		padding: 0.35rem 0.55rem;
		border-radius: 8px;
		background: color-mix(in srgb, var(--down) 16%, transparent);
		border: 1px solid color-mix(in srgb, var(--down) 55%, transparent);
		color: var(--text);
		font-weight: 700;
		font-size: 0.85rem;
	}
	.ok {
		margin: 0;
		padding: 0.35rem 0.55rem;
		border-radius: 8px;
		background: color-mix(in srgb, var(--up) 14%, transparent);
		border: 1px solid color-mix(in srgb, var(--up) 45%, transparent);
		font-weight: 700;
		font-size: 0.85rem;
	}
	.block {
		padding: 0.5rem 0.6rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	.agents ul,
	.rivals,
	.costs,
	.refused {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.25rem;
	}
	.row {
		display: grid;
		grid-template-columns: 1.9rem 1.9rem minmax(0, 1fr) 2.6rem 4rem auto;
		align-items: center;
		gap: 0.35rem;
		padding: 0.2rem 0.35rem;
		border-radius: 8px;
		background: var(--surface-2);
	}
	.row.gone {
		opacity: 0.5;
	}
	.row.moving,
	.row.closing {
		background: color-mix(in srgb, var(--warn) 10%, var(--surface-2));
	}
	.row .role {
		display: grid;
		place-items: center;
		height: 1.2rem;
		border-radius: 4px;
		background: var(--rc);
		color: #0b0e13;
		font-size: 0.62rem;
		font-weight: 900;
	}
	.id {
		font-size: 0.72rem;
		color: var(--text-3);
		font-weight: 700;
	}
	.tgt {
		font-weight: 800;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.to {
		color: var(--warn);
	}
	.cap {
		text-align: right;
		color: var(--text-2);
		font-size: 0.8rem;
	}
	.pnl {
		text-align: right;
		font-weight: 800;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.btns {
		display: flex;
		gap: 0.2rem;
		justify-content: flex-end;
	}
	.mini {
		min-height: 2rem;
		min-width: 2.6rem;
		padding: 0.15rem 0.45rem;
		font-size: 0.76rem;
		font-weight: 800;
		border-radius: 7px;
		font-variant-numeric: tabular-nums;
	}
	.mini.recall {
		color: #fff;
		background: color-mix(in srgb, var(--down) 80%, #000);
		border-color: var(--down);
	}
	.mini.recall:disabled {
		color: var(--text-3);
		background: none;
		border-color: var(--stage-line);
	}
	.state {
		font-size: 0.68rem;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--text-3);
	}
	.rowerr {
		grid-column: 1 / -1;
		font-size: 0.78rem;
	}
	.empty {
		font-size: 0.75rem;
		color: var(--text-3);
		padding: 0.3rem 0.1rem;
	}
	.scout {
		margin: 0.3rem 0 0;
		font-size: 0.75rem;
		color: var(--gold);
		font-weight: 700;
	}
	.pair {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 0.5rem;
	}
	.rivals li {
		display: grid;
		grid-template-columns: 1.2rem minmax(0, 1fr) auto auto auto;
		align-items: center;
		gap: 0.35rem;
		font-size: 0.8rem;
	}
	.dot {
		display: grid;
		place-items: center;
		width: 1.2rem;
		height: 1.2rem;
		border-radius: 4px;
		background: var(--c);
		color: #0b0e13;
		font-size: 0.65rem;
		font-weight: 900;
	}
	.rname {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		font-weight: 700;
	}
	.rivals .on {
		font-size: 0.55rem;
	}
	.cnt {
		color: var(--text-3);
		font-size: 0.72rem;
	}
	.costs li {
		display: grid;
		grid-template-columns: 2.4rem 3.6rem minmax(0, 1fr) auto;
		gap: 0.3rem;
		font-size: 0.75rem;
	}
	.at {
		color: var(--text-3);
	}
	.op {
		font-weight: 800;
		text-transform: uppercase;
		font-size: 0.64rem;
		letter-spacing: 0.06em;
		align-self: center;
	}
	.what {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.fee {
		color: var(--down);
	}
	.refused {
		margin-top: 0.35rem;
	}
	.refused li {
		font-size: 0.72rem;
		color: var(--warn);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	/* A laptop and a tablet: the picker above, agents and the rest under it. */
	@container console (max-width: 1100px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
		.bar {
			grid-template-columns: auto minmax(0, 1fr) auto;
		}
		.facts {
			grid-column: 1 / -1;
			flex-wrap: wrap;
			gap: 0.4rem 1rem;
		}
	}
	/* A phone: watch and recall. The picker and the hire bar go; each row keeps its recall. */
	@container console (max-width: 600px) {
		.kick {
			display: none;
		}
		.left {
			display: none;
		}
		.pair {
			grid-template-columns: minmax(0, 1fr);
		}
		.row {
			grid-template-columns: 1.9rem minmax(0, 1fr) 4rem auto;
		}
		.row .id,
		.row .cap {
			display: none;
		}
		.mini:not(.recall) {
			display: none;
		}
		.mini.recall {
			min-height: 2.6rem;
			min-width: 3.4rem;
		}
	}
</style>
