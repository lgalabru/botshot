<script lang="ts">
	// One desk as a column: who runs it right now (the house desk head, or a person LIVE), its
	// worth, treasury and wage bill, and its agents as rows. A hire slides in; a recall greys its
	// row, which shows its final profit and then leaves; a moving agent says where it is going; a
	// desk in arrears or with an agent blown out says so across its head.
	import { flip } from 'svelte/animate';
	import { prefersReducedMotion } from 'svelte/motion';
	import { fade, fly } from 'svelte/transition';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import TickNumber from '../../show/TickNumber.svelte';
	import type { DeskView } from './types.ts';
	import type { AgentRow, DeskFlag } from './view.ts';
	import { credits, deskColor, kilo, ordinal, ROLE_SHORT, ROLE_WORDS, signedCredits, WHY_WORDS } from './view.ts';

	let {
		desk,
		rows,
		hiddenGone,
		wages,
		flag,
		start,
		over,
		you = false,
		maxAgents
	}: {
		desk: DeskView;
		rows: AgentRow[];
		hiddenGone: number;
		/** Per minute of show clock. */
		wages: number;
		flag: DeskFlag;
		start: number;
		over: boolean;
		you?: boolean;
		maxAgents: number;
	} = $props();

	const live = $derived(desk.control === 'console' && !over);
	const delta = $derived(desk.worth - start);
	const motion = $derived(prefersReducedMotion.current ? 0 : 1);
	const working = $derived(rows.filter((r) => !r.gone).length);
	const FLAG_WORDS = { arrears: 'In arrears', blown: 'Agent blown out', walkout: 'Walkout' } as const;
</script>

<article class={['desk', { live, you, out: desk.rank === 0 }]} style:--c={deskColor(desk.desk)} aria-label="Desk {desk.desk}: {desk.name}">
	<header class="head">
		<span class="letter">{desk.desk}</span>
		<div class="id">
			<div class="name" title={desk.name}>
				{#if desk.seat_id}<SeatAvatar seatId={desk.seat_id} size={16} />{/if}
				<span>{desk.name}</span>
			</div>
			<div class="entry" title={desk.entry}>{desk.seat_id ? desk.entry : 'House filler'}</div>
		</div>
		{#if live}
			<span class="ctl live" title="A person at the console runs this desk">● LIVE</span>
		{:else}
			<span class={['ctl', { thinking: desk.thinking && !over }]} title={desk.thinking ? 'The house desk head is deciding' : 'The house desk head runs this desk'}>
				HOUSE{#if desk.thinking && !over}<i class="dots" aria-hidden="true"><b></b><b></b><b></b></i>{/if}
			</span>
		{/if}
	</header>

	<div class="money">
		<div class="worth">
			<span class="rank">{ordinal(desk.rank)}</span>
			<b class="num"><TickNumber value={desk.worth} format={credits} /></b>
			<span class={['delta', 'num', delta > 0 ? 'up' : delta < 0 ? 'down' : '']}>{signedCredits(delta)}</span>
		</div>
		<dl class="facts">
			<div><dt>Treasury</dt><dd class={['num', { neg: desk.treasury < 0 }]}>{credits(desk.treasury)}</dd></div>
			<div><dt>Wages</dt><dd class="num">{credits(wages)}<small>/min</small></dd></div>
			<div><dt>Fees</dt><dd class="num">{credits(desk.fees_paid)}</dd></div>
		</dl>
	</div>

	{#if flag}
		<div class={['flag', flag]} role="status" in:fly={{ y: -6, duration: 250 * motion }}>{FLAG_WORDS[flag]}{#if flag === 'arrears'} · treasury {credits(desk.treasury)}{/if}</div>
	{/if}

	<ul class="agents" aria-label="Agents">
		{#each rows as a (a.agent_id)}
			<li
				class={['agent', a.role, a.status, { gone: a.gone }]}
				animate:flip={{ duration: 400 * motion }}
				in:fly={{ x: -28, duration: 420 * motion }}
				out:fade={{ duration: 500 * motion }}
			>
				<span class="role" title={ROLE_WORDS[a.role]}>{ROLE_SHORT[a.role]}</span>
				<span class="target">
					{#if a.status === 'moving'}<span class="from">{a.target}</span><span class="to">{a.to ? `→ ${a.to}` : 'moving'}</span>
					{:else}{a.target}{/if}
				</span>
				<span class="cap num">{a.role === 'scout' ? '' : kilo(a.capital)}</span>
				{#if a.gone}
					<span class="end">{a.gone_why ? WHY_WORDS[a.gone_why] : 'gone'}</span>
					<span class={['pnl', 'num', a.pnl > 0 ? 'up' : a.pnl < 0 ? 'down' : '']}>{signedCredits(a.pnl)}</span>
				{:else if a.status === 'closing'}
					<span class="end">closing</span>
					<span class={['pnl', 'num', a.pnl > 0 ? 'up' : a.pnl < 0 ? 'down' : '']}>{signedCredits(a.pnl)}</span>
				{:else if a.role === 'scout'}
					<span class="end">scouting</span>
					<span class={['pnl', 'num', { down: Math.round(a.wages_paid) > 0 }]}>{signedCredits(-a.wages_paid)}</span>
				{:else}
					<span class={['arrow', a.dir]} aria-hidden="true">{over ? '' : a.dir === 'up' ? '▲' : a.dir === 'down' ? '▼' : ''}</span>
					<span class={['pnl', 'num', a.pnl > 0 ? 'up' : a.pnl < 0 ? 'down' : '']}>{signedCredits(a.pnl)}</span>
				{/if}
			</li>
		{:else}
			<li class="none">{over ? 'No agents at the bell' : desk.agents.length ? 'No agents left: the treasury earns nothing' : 'No agents yet: the treasury earns nothing'}</li>
		{/each}
	</ul>
	<footer class="foot">
		<span class="num">{working}/{maxAgents} agents</span>
		{#if hiddenGone}<span>· {hiddenGone} off the desk earlier</span>{/if}
		<span class="tp num">trading {signedCredits(desk.trading_pnl)}</span>
	</footer>
</article>

<style>
	.desk {
		display: grid;
		grid-template-rows: auto auto auto minmax(0, 1fr) auto;
		gap: 0.3rem;
		padding: 0.45rem 0.55rem 0.35rem;
		border-radius: var(--radius);
		background: linear-gradient(180deg, color-mix(in srgb, var(--c) 10%, var(--stage-panel)), var(--stage-panel) 40%);
		border: 1px solid color-mix(in srgb, var(--c) 35%, var(--stage-line));
		border-top: 4px solid var(--c);
		min-width: 0;
		min-height: 0;
		overflow: hidden;
		transition: box-shadow 0.4s;
	}
	.desk.live {
		box-shadow:
			0 0 0 2px color-mix(in srgb, var(--down) 70%, transparent),
			0 0 22px color-mix(in srgb, var(--down) 25%, transparent);
	}
	.desk.you {
		outline: 2px dashed color-mix(in srgb, var(--c) 70%, transparent);
		outline-offset: 2px;
	}
	.head {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.45rem;
	}
	.letter {
		display: grid;
		place-items: center;
		width: 1.9rem;
		height: 1.9rem;
		border-radius: 8px;
		background: var(--c);
		color: #0b0e13;
		font-family: var(--display);
		font-weight: 900;
		font-size: 1.15rem;
	}
	.id {
		min-width: 0;
		line-height: 1.15;
	}
	.name {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		font-weight: 850;
		font-size: 0.95rem;
		min-width: 0;
	}
	.name span {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.name :global(svg) {
		flex: none;
	}
	.entry {
		font-size: 0.66rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.ctl {
		display: inline-flex;
		align-items: center;
		gap: 0.25rem;
		padding: 0.15rem 0.45rem;
		border-radius: 999px;
		font-size: 0.64rem;
		font-weight: 900;
		letter-spacing: 0.1em;
		color: var(--text-2);
		border: 1px solid var(--stage-line);
		white-space: nowrap;
	}
	.ctl.live {
		color: #fff;
		background: var(--down);
		border-color: var(--down);
		animation: onair 1.6s ease-in-out infinite;
	}
	.dots {
		display: inline-flex;
		gap: 2px;
	}
	.dots b {
		width: 3px;
		height: 3px;
		border-radius: 50%;
		background: currentColor;
		animation: blink 1.2s infinite;
	}
	.dots b:nth-child(2) {
		animation-delay: 0.2s;
	}
	.dots b:nth-child(3) {
		animation-delay: 0.4s;
	}
	.money {
		display: grid;
		gap: 0.1rem;
	}
	.worth {
		display: flex;
		align-items: baseline;
		gap: 0.4rem;
	}
	.rank {
		font-size: 0.72rem;
		font-weight: 800;
		color: var(--text-3);
	}
	.worth b {
		font-family: var(--display);
		font-size: 1.55rem;
		font-weight: 900;
		line-height: 1;
	}
	.delta {
		font-size: 0.82rem;
		font-weight: 800;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.facts {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.3rem;
		margin: 0;
	}
	.facts div {
		min-width: 0;
	}
	dt {
		font-size: 0.56rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-size: 0.85rem;
		font-weight: 750;
		white-space: nowrap;
	}
	dd small {
		font-size: 0.62rem;
		color: var(--text-3);
		margin-left: 0.1rem;
	}
	dd.neg {
		color: var(--down);
	}
	.flag {
		padding: 0.15rem 0.5rem;
		border-radius: 6px;
		font-size: 0.7rem;
		font-weight: 900;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		text-align: center;
		color: #fff;
		background: var(--down);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.flag.arrears {
		animation: alarm 1s ease-in-out infinite alternate;
	}
	.agents {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: start;
		gap: 0.16rem;
		min-height: 0;
		overflow: hidden;
	}
	.agent {
		display: grid;
		grid-template-columns: 1.75rem minmax(0, 1fr) 2.4rem 3.9rem 3.6rem;
		align-items: center;
		gap: 0.3rem;
		padding: 0.12rem 0.35rem;
		border-radius: 6px;
		background: color-mix(in srgb, var(--surface-2) 75%, transparent);
		font-size: 0.8rem;
		height: 1.45rem;
	}
	.agent .arrow {
		text-align: right;
		font-size: 0.62rem;
	}
	.arrow.up {
		color: var(--up);
	}
	.arrow.down {
		color: var(--down);
	}
	.role {
		display: grid;
		place-items: center;
		height: 1.05rem;
		border-radius: 4px;
		font-size: 0.6rem;
		font-weight: 900;
		letter-spacing: 0.04em;
		color: #0b0e13;
		background: var(--rc);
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
	.target {
		font-weight: 800;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.from {
		color: var(--text-3);
		text-decoration: line-through;
		margin-right: 0.25rem;
	}
	.to {
		color: var(--warn);
	}
	.cap {
		color: var(--text-2);
		text-align: right;
		font-size: 0.74rem;
	}
	.end {
		font-size: 0.62rem;
		font-weight: 800;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--text-3);
		text-align: right;
		white-space: nowrap;
	}
	.pnl {
		text-align: right;
		font-weight: 800;
	}
	.agent.closing {
		background: color-mix(in srgb, var(--warn) 10%, transparent);
	}
	.agent.moving {
		background: color-mix(in srgb, var(--warn) 8%, transparent);
	}
	.agent.gone {
		opacity: 0.5;
		filter: grayscale(0.9);
	}
	.agent.gone .target {
		text-decoration: line-through;
	}
	.none {
		font-size: 0.72rem;
		color: var(--text-3);
		padding: 0.3rem 0.1rem;
	}
	.foot {
		display: flex;
		gap: 0.3rem;
		font-size: 0.64rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
	}
	.tp {
		margin-left: auto;
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	@keyframes onair {
		50% {
			box-shadow: 0 0 10px color-mix(in srgb, var(--down) 70%, transparent);
		}
	}
	@keyframes blink {
		0%,
		100% {
			opacity: 0.25;
		}
		50% {
			opacity: 1;
		}
	}
	@keyframes alarm {
		from {
			background: color-mix(in srgb, var(--down) 70%, #000);
		}
		to {
			background: var(--down);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.ctl.live,
		.dots b,
		.flag.arrears {
			animation: none;
		}
	}
</style>
