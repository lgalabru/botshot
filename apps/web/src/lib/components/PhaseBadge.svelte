<script lang="ts">
	import type { Phase } from '../api/types.ts';
	import { PHASE_LABEL } from '../phase.ts';
	import Icon, { type IconName } from './Icon.svelte';

	let { phase, large = false }: { phase: Phase; large?: boolean } = $props();

	const ICON: Record<Phase, IconName> = {
		draft: 'pencil',
		registration: 'door',
		locked: 'lock',
		running: 'dot',
		paused: 'pause',
		intermission: 'clock',
		finished: 'flag',
		cancelled: 'x'
	};
</script>

<span class={['phase', phase, { large }]} data-phase={phase}>
	<Icon name={ICON[phase]} size={large ? 16 : 13} />
	{PHASE_LABEL[phase]}
</span>

<style>
	.phase {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		font-size: 0.78rem;
		font-weight: 650;
		padding: 0.1rem 0.55rem;
		border-radius: 999px;
		border: 1px solid var(--border-strong);
		color: var(--text-2);
		background: var(--surface-2);
		white-space: nowrap;
	}
	.large {
		font-size: 0.95rem;
		padding: 0.25rem 0.8rem;
	}
	.registration {
		color: var(--info);
		border-color: color-mix(in srgb, var(--info) 50%, transparent);
		background: var(--info-bg);
	}
	.locked,
	.intermission {
		color: var(--warn);
		border-color: color-mix(in srgb, var(--warn) 50%, transparent);
		background: var(--warn-bg);
	}
	.running {
		color: var(--live);
		border-color: color-mix(in srgb, var(--live) 60%, transparent);
		background: color-mix(in srgb, var(--live) 14%, transparent);
	}
	.running :global(.icon) {
		animation: pulse 1.6s ease-in-out infinite;
	}
	.paused {
		color: var(--warn);
		border-color: var(--warn);
	}
	.finished {
		color: var(--good);
		border-color: color-mix(in srgb, var(--good) 50%, transparent);
		background: var(--good-bg);
	}
	.cancelled {
		text-decoration: line-through;
	}
	@keyframes pulse {
		50% {
			opacity: 0.35;
		}
	}
</style>
