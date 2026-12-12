<script lang="ts">
	// What a seat sees about its own agent: what it aims for against what it holds, the last call
	// it paid for (prompt size, tokens, the credits held and charged, the raw answer), when it
	// thinks next on its own, and the brief and options it runs on.
	import { countdownText } from '../../show/format.ts';
	import { SYMS, type AgentView, type BurnMine } from './types.ts';
	import { credits, optionRows, rate, signedCredits, TIER_COLOR, TRIGGER_WORD } from './view.ts';

	let { mine, agent }: { mine: BurnMine; agent: AgentView | null } = $props();

	const call = $derived(mine.last_call);
	const options = $derived(optionRows(mine.options));
	const STATUS: Record<string, string> = { ok: 'answer applied', invalid: 'answer unreadable', late: 'too late', failed: 'endpoint failed' };
</script>

<section class="seat" aria-label="Your agent">
	<div class="head">
		<h3>Your agent</h3>
		{#if agent}
			<span class="facts">
				<span><span class="k">wallet</span> <b class="num">{credits(agent.wallet)}</b></span>
				<span><span class="k">burn</span> <b class="num">{credits(agent.burn_per_min)}/min</b></span>
				<span><span class="k">trading</span> <b class={['num', agent.trading_pnl >= 0 ? 'up' : 'down']}>{signedCredits(agent.trading_pnl)}</b></span>
				<span><span class="k">thinking</span> <b class="num down">{credits(-agent.spent_thinking)}</b></span>
				<span><span class="k">desk</span> <b class="num">{credits(-agent.spent_desk)}</b></span>
			</span>
		{/if}
	</div>

	<div class="grid">
		<div class="block">
			<h4>Aim and holdings</h4>
			{#if agent}
				<table class="aims">
					<thead><tr><th>Token</th><th>Target</th><th class="r">Holding</th></tr></thead>
					<tbody>
						{#each SYMS as s (s)}
							{@const t = agent.targets[s]}
							<tr>
								<td><b>{s}</b></td>
								<td>
									<span class="aim" aria-label="Target {Math.round(t * 100)}%">
										<i class={t >= 0 ? 'long' : 'short'} style:left="{t >= 0 ? 50 : 50 + t * 50}%" style:width="{Math.abs(t) * 50}%"></i>
										<span class="mid"></span>
									</span>
									<span class="num pctv">{t > 0 ? '+' : t < 0 ? '−' : ''}{Math.round(Math.abs(t) * 100)}%</span>
								</td>
								<td class="r num">{agent.positions[s] < 0 ? '−' : ''}{Math.abs(agent.positions[s]).toFixed(1)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
				<p class="tiny muted">Target: share of the exposure limit the last answer asked for; long right, short left.</p>
			{/if}
			<p class="next">
				{#if agent?.thinking}
					Thinking now: a <b style:color={TIER_COLOR[agent.thinking.tier]}>{agent.thinking.tier}</b> call about {TRIGGER_WORD[agent.thinking.trigger]}, {credits(agent.thinking.reserved)} held.
				{:else if mine.next_routine_in_ms != null}
					Next routine call in <b class="num">{countdownText(mine.next_routine_in_ms)}</b>, sooner if news lands or the market moves.
				{:else if agent?.status === 'out'}
					Your agent is out.
				{:else}
					No routine call set: it thinks only on news or a move.
				{/if}
			</p>
		</div>

		<div class="block">
			<h4>Last call</h4>
			{#if call}
				<div class="callfacts">
					<span class="tier" style:--t={TIER_COLOR[call.tier]}>{call.tier}</span>
					<span>about {TRIGGER_WORD[call.trigger]}</span>
					<span class={['status', call.status === 'ok' ? 'good' : 'bad']}>{STATUS[call.status] ?? call.status}</span>
				</div>
				<dl>
					<div><dt>Prompt</dt><dd class="num">{credits(call.prompt_bytes)} B</dd></div>
					<div><dt>Tokens in / out</dt><dd class="num">{credits(call.prompt_tokens)} / {credits(call.completion_tokens)}</dd></div>
					<div><dt>Held</dt><dd class="num">{rate(call.reserved)}</dd></div>
					<div><dt>Charged</dt><dd class="num strong">{rate(call.charge)}</dd></div>
				</dl>
				<pre class="answer" aria-label="The raw answer">{call.answer || '(no answer text)'}</pre>
			{:else}
				<p class="muted small">No call yet.</p>
			{/if}
		</div>

		<div class="block">
			<h4>Brief and options</h4>
			<pre class="brief">{mine.brief || '(empty brief: the house rules only)'}</pre>
			<dl class="opts">
				{#each options as o (o.label)}<div><dt>{o.label}</dt><dd>{o.value}</dd></div>{/each}
			</dl>
		</div>
	</div>
</section>

<style>
	.seat {
		display: grid;
		gap: 0.7rem;
	}
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		justify-content: space-between;
		gap: 0.5rem 1rem;
	}
	h3 {
		margin: 0;
	}
	.facts {
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem 1rem;
		font-size: 0.9rem;
	}
	.k {
		color: var(--text-3);
		font-size: 0.72rem;
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.8rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.45rem;
		min-width: 0;
		padding: 0.7rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
	}
	h4 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.aims {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.85rem;
	}
	.aims th {
		text-align: left;
		font-size: 0.66rem;
		color: var(--text-3);
		text-transform: uppercase;
		letter-spacing: 0.06em;
		padding: 0.15rem 0.2rem;
	}
	.aims th.r {
		text-align: right;
	}
	.aims td {
		padding: 0.2rem;
	}
	.aims td:nth-child(2) {
		display: flex;
		align-items: center;
		gap: 0.4rem;
	}
	.r {
		text-align: right;
	}
	.aim {
		position: relative;
		flex: 1;
		height: 0.55rem;
		border-radius: 999px;
		background: color-mix(in srgb, var(--text) 10%, transparent);
		overflow: hidden;
	}
	.aim i {
		position: absolute;
		top: 0;
		bottom: 0;
		transition:
			left 0.5s,
			width 0.5s;
	}
	.aim i.long {
		background: var(--up);
	}
	.aim i.short {
		background: var(--bad);
	}
	.mid {
		position: absolute;
		left: 50%;
		top: 0;
		bottom: 0;
		width: 1px;
		background: var(--text-3);
	}
	.pctv {
		width: 3rem;
		text-align: right;
	}
	.next {
		margin: 0;
		font-size: 0.85rem;
	}
	.callfacts {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
		font-size: 0.85rem;
	}
	.tier {
		font-weight: 800;
		color: var(--t);
		padding: 0 0.4rem;
		border-radius: 4px;
		border: 1px solid color-mix(in srgb, var(--t) 50%, transparent);
	}
	.status {
		font-weight: 700;
		font-size: 0.78rem;
	}
	.good,
	.up {
		color: var(--up);
	}
	.bad,
	.down {
		color: var(--bad);
	}
	dl {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.35rem 0.8rem;
		margin: 0;
	}
	dt {
		font-size: 0.66rem;
		color: var(--text-3);
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}
	dd {
		margin: 0;
		font-weight: 650;
	}
	.strong {
		font-weight: 850;
	}
	pre {
		margin: 0;
		padding: 0.5rem;
		border-radius: 6px;
		background: var(--surface);
		border: 1px solid var(--border);
		font-size: 0.76rem;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		max-height: 9rem;
		overflow: auto;
	}
	@media (max-width: 1100px) {
		.grid {
			grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		}
		.grid > :last-child {
			grid-column: 1 / -1;
		}
	}
	@media (max-width: 700px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
