<script lang="ts">
	// A seat's generated avatar: its colour slot as the tile, its mirrored glyph on top. Both come
	// from the seat id (seats.ts), so the same seat looks the same in every component.
	import { seatColor, seatGlyph } from './seats.ts';

	let {
		seatId,
		name = null,
		size = 28,
		out = false,
		ring = false
	}: {
		seatId: string;
		/** For the accessible label; the avatar is decorative without it. */
		name?: string | null;
		size?: number;
		/** Out of the game: greyed. */
		out?: boolean;
		/** A highlight ring, for "you" or the winner. */
		ring?: boolean;
	} = $props();

	const cells = $derived(seatGlyph(seatId));
</script>

<svg
	class={['avatar', { out, ring }]}
	width={size}
	height={size}
	viewBox="0 0 28 28"
	style:--c={seatColor(seatId)}
	role={name ? 'img' : undefined}
	aria-label={name ?? undefined}
	aria-hidden={name ? undefined : 'true'}
>
	<rect class="tile" x="0.5" y="0.5" width="27" height="27" rx="7" />
	{#each cells as on, i (i)}
		{#if on}<rect class="cell" x={4 + (i % 5) * 4} y={4 + Math.floor(i / 5) * 4} width="4" height="4" rx="0.6" />{/if}
	{/each}
</svg>

<style>
	.avatar {
		flex: none;
		display: block;
		transition:
			filter 0.5s,
			opacity 0.5s;
	}
	.tile {
		fill: var(--c);
		stroke: color-mix(in srgb, var(--c) 60%, #000);
		stroke-width: 1;
	}
	.cell {
		fill: rgba(5, 8, 12, 0.62);
	}
	.ring .tile {
		stroke: var(--text);
		stroke-width: 1.6;
	}
	.out {
		filter: grayscale(1);
		opacity: 0.45;
	}
</style>
