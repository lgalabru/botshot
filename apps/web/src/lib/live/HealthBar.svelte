<script lang="ts">
	// How far a Trader is from liquidation. Driven by the margin ratio, where 1.0 is liquidation:
	// the bar is full when safe and empties as the ratio climbs. The word beside it carries the
	// same meaning as the colour.
	import { marginState } from './model.ts';

	let { ratio, knockedOut = false, name }: { ratio: number | null; knockedOut?: boolean; name: string } = $props();

	const state = $derived(marginState(ratio, knockedOut));
	const health = $derived(knockedOut ? 0 : ratio == null ? 1 : Math.max(0, Math.min(1, 1 - ratio)));
</script>

<div class="health">
	<div class="labels">
		<span class={['word', state.level]}>{state.label}</span>
		<span class="tiny muted num">
			{#if ratio != null && !knockedOut}margin ratio {ratio.toFixed(2)} / 1.00{:else if knockedOut}liquidated{:else}no margin{/if}
		</span>
	</div>
	<div
		class={['track', state.level]}
		role="meter"
		aria-label={`${name} health`}
		aria-valuemin={0}
		aria-valuemax={100}
		aria-valuenow={Math.round(health * 100)}
		aria-valuetext={`${Math.round(health * 100)}% health, ${state.label}`}
	>
		<div class="fill" style:width={`${health * 100}%`}></div>
		<!-- Ticks at the thresholds where the word changes. -->
		<span class="tick" style:left="45%"></span>
		<span class="tick" style:left="20%"></span>
	</div>
</div>

<style>
	.health {
		display: grid;
		gap: 0.25rem;
	}
	.labels {
		display: flex;
		justify-content: space-between;
		gap: 0.5rem;
		align-items: baseline;
	}
	.word {
		font-weight: 700;
		font-size: 0.85rem;
	}
	.word.safe {
		color: var(--good);
	}
	.word.tight {
		color: var(--warn);
	}
	.word.danger,
	.word.out {
		color: var(--bad);
	}
	.track {
		position: relative;
		height: 12px;
		border-radius: 6px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.fill {
		height: 100%;
		border-radius: 6px;
		background: var(--good);
		transition: width 0.25s linear;
	}
	.track.tight .fill {
		background: var(--warn);
	}
	.track.danger .fill {
		background: var(--bad);
		animation: throb 0.9s ease-in-out infinite;
	}
	.track.none .fill {
		background: var(--text-3);
	}
	.tick {
		position: absolute;
		top: 0;
		bottom: 0;
		width: 2px;
		background: var(--surface);
		opacity: 0.8;
	}
	@keyframes throb {
		50% {
			opacity: 0.55;
		}
	}
</style>
