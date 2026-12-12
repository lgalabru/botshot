<script lang="ts">
	// Where we are in the match: one segment per stage, done ones filled, the current one pulsing,
	// with the phase inside the stage in words.
	let {
		count,
		current,
		label = 'Stage',
		phase = '',
		finished = false,
		names = []
	}: {
		count: number;
		/** Index of the stage in progress or next. */
		current: number;
		label?: string;
		phase?: string;
		finished?: boolean;
		/** Optional names per stage: "Quarter-finals". */
		names?: string[];
	} = $props();

	const stages = $derived(Array.from({ length: Math.max(1, count) }, (_, i) => i));
</script>

<div class="strip" role="group" aria-label="{label} {Math.min(current + 1, count)} of {count}{phase ? `, ${phase}` : ''}">
	<div class="segments">
		{#each stages as i (i)}
			{@const state = finished || i < current ? 'done' : i === current ? 'now' : 'next'}
			<div class={['seg', state]} title={names[i] ?? `${label} ${i + 1}`}>
				<span class="n">{names[i] ?? `${label} ${i + 1}`}</span>
			</div>
		{/each}
	</div>
	{#if phase}<div class="phase">{phase}</div>{/if}
</div>

<style>
	.strip {
		display: grid;
		gap: 0.3rem;
		min-width: 0;
	}
	.segments {
		display: flex;
		gap: 4px;
	}
	.seg {
		flex: 1;
		min-width: 0;
		position: relative;
		padding-top: 7px;
	}
	.seg::before {
		content: '';
		position: absolute;
		top: 0;
		left: 0;
		right: 0;
		height: 4px;
		border-radius: 2px;
		background: var(--surface-3);
	}
	.done::before {
		background: var(--accent);
	}
	.now::before {
		background: linear-gradient(90deg, var(--accent), color-mix(in srgb, var(--accent) 30%, transparent));
		background-size: 200% 100%;
		animation: run 1.6s linear infinite;
	}
	.n {
		display: block;
		font-size: 0.68rem;
		font-weight: 750;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.now .n {
		color: var(--text);
	}
	.done .n {
		color: var(--text-2);
	}
	.phase {
		font-weight: 700;
		font-size: 0.95rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	@keyframes run {
		from {
			background-position: 100% 0;
		}
		to {
			background-position: -100% 0;
		}
	}
</style>
