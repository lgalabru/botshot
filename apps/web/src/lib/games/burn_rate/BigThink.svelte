<script lang="ts">
	// The latest big think: an agent staking a large share of its wallet on one expensive call.
	// It shows who, which tier, the share and the credits held, then the charge when the answer
	// lands, a countdown to the verdict, and the verdict itself: did the trading it bought pay for
	// the thinking?
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import { credits, signedCredits, TIER_COLOR, type BigThinkState } from './view.ts';

	let { state, seatName, share }: { state: BigThinkState | null; seatName: (id: string | null) => string; share: number } = $props();

	const PHASE = { thinking: 'thinking…', waiting: 'answered · verdict in', paid_off: 'paid off', did_not: 'did not pay' } as const;
</script>

<section class={['big', state?.phase ?? 'none']} aria-label="Big think" style:--c={state ? seatColor(state.big.seat_id) : 'var(--text-3)'}>
	<h3>Big think</h3>
	{#if state}
		{@const b = state.big}
		<div class="who">
			<SeatAvatar seatId={b.seat_id} size={30} />
			<span class="name">{seatName(b.seat_id)}</span>
		</div>
		<div class="stake">
			<span class="share num">{Math.round(b.share * 100)}%</span>
			<span class="of">of its wallet on one <b style:color={TIER_COLOR[b.tier]}>{b.tier}</b> call</span>
		</div>
		<dl>
			<div><dt>held</dt><dd class="num">{credits(b.reserved)}</dd></div>
			<div><dt>charged</dt><dd class="num">{b.charge == null ? '…' : credits(b.charge)}</dd></div>
			{#if state.pnl != null}<div><dt>trading</dt><dd class={['num', state.pnl >= 0 ? 'up' : 'down']}>{signedCredits(state.pnl)}</dd></div>{/if}
		</dl>
		<div class="verdict">
			{PHASE[state.phase]}{#if state.phase === 'waiting' && state.verdictInMs != null}{' '}<span class="num">{Math.ceil(state.verdictInMs / 1000)} s</span>{/if}
		</div>
	{:else}
		<p class="none-yet">None yet. A call that holds {Math.round(share * 100)}% or more of an agent's wallet is a big think, and gets a verdict: did it pay?</p>
	{/if}
</section>

<style>
	.big {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		align-content: start;
		gap: 0.35rem;
		min-height: 0;
		overflow: hidden;
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-radius: var(--radius);
		padding: 0.5rem 0.65rem;
	}
	.thinking,
	.waiting {
		border-color: color-mix(in srgb, #7c4dff 60%, transparent);
		background: color-mix(in srgb, #7c4dff 12%, var(--stage-panel));
	}
	.paid_off {
		border-color: color-mix(in srgb, var(--up) 60%, transparent);
		background: color-mix(in srgb, var(--up) 10%, var(--stage-panel));
	}
	.did_not {
		border-color: color-mix(in srgb, var(--bad) 45%, transparent);
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: #b9a2ff;
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		min-width: 0;
	}
	.name {
		font-weight: 800;
		color: var(--c);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.stake {
		display: flex;
		align-items: baseline;
		gap: 0.4rem;
		flex-wrap: wrap;
	}
	.share {
		font-family: var(--display);
		font-weight: 900;
		font-size: 2rem;
		line-height: 1;
	}
	.of {
		font-size: 0.78rem;
		color: var(--text-2);
	}
	dl {
		display: flex;
		gap: 0.9rem;
		margin: 0;
	}
	dt {
		font-size: 0.6rem;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.1em;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-weight: 800;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--bad);
	}
	.verdict {
		font-weight: 850;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		font-size: 0.8rem;
		color: #b9a2ff;
	}
	.thinking .verdict {
		animation: pulse 1s ease-in-out infinite;
	}
	.paid_off .verdict {
		color: var(--up);
	}
	.did_not .verdict {
		color: var(--bad);
	}
	.none-yet {
		margin: 0;
		font-size: 0.78rem;
		color: var(--text-3);
	}
	@keyframes pulse {
		50% {
			opacity: 0.45;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.thinking .verdict {
			animation: none;
		}
	}
</style>
