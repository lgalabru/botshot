<script lang="ts">
	// Avatar and name, in the seat's colour. The name is always shown: colour is never the only
	// signal.
	import SeatAvatar from './SeatAvatar.svelte';
	import { seatColor } from './seats.ts';

	let {
		seatId,
		name,
		size = 22,
		sub = null,
		out = false,
		you = false
	}: { seatId: string; name: string; size?: number; sub?: string | null; out?: boolean; you?: boolean } = $props();
</script>

<span class={['badge', { out }]} style:--c={seatColor(seatId)}>
	<SeatAvatar {seatId} {size} {out} ring={you} />
	<span class="text">
		<span class="name">{name}{#if you}<span class="you">you</span>{/if}</span>
		{#if sub}<span class="sub">{sub}</span>{/if}
	</span>
</span>

<style>
	.badge {
		display: inline-flex;
		align-items: center;
		gap: 0.45rem;
		min-width: 0;
	}
	.text {
		display: grid;
		min-width: 0;
		line-height: 1.2;
	}
	.name {
		font-weight: 650;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		border-bottom: 2px solid color-mix(in srgb, var(--c) 70%, transparent);
		padding-bottom: 1px;
	}
	.sub {
		font-size: 0.75rem;
		color: var(--text-2);
	}
	.you {
		font-size: 0.62rem;
		font-weight: 750;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		margin-left: 0.4rem;
		padding: 0 0.3rem;
		border-radius: 3px;
		background: var(--text);
		color: var(--bg);
		vertical-align: 0.1em;
	}
	.out .name {
		color: var(--text-3);
		text-decoration: line-through;
		border-bottom-color: transparent;
	}
</style>
