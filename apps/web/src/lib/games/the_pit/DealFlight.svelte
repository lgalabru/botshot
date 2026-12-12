<script lang="ts">
	// A deal's tokens crossing the stage: what the maker gave flies from its card to the taker's,
	// what it got flies back, at the same moment both cards change. Only deals that happen while
	// the view is open fly; a replay seek or a reconnect does not replay them. Nothing moves with
	// reduced motion.
	import { onDestroy } from 'svelte';
	import { prefersReducedMotion } from 'svelte/motion';
	import Token from './Token.svelte';
	import type { Deal, KindInfo } from './types.ts';
	import { bagEntries, kindColor, kindOrder } from './view.ts';

	let { deals, kinds, host }: { deals: Deal[]; kinds: KindInfo[]; host: HTMLElement | undefined } = $props();

	interface Sprite {
		key: string;
		kind: string;
		x: number;
		y: number;
		dx: number;
		dy: number;
		delay: number;
	}

	let sprites = $state<Sprite[]>([]);
	let seen: number | null = null;
	const timers = new Set<ReturnType<typeof setTimeout>>();

	function centre(seat: string): { x: number; y: number } | null {
		const el = host?.querySelector<HTMLElement>(`[data-seat="${CSS.escape(seat)}"]`);
		if (!el || !host) return null;
		const a = el.getBoundingClientRect();
		const b = host.getBoundingClientRect();
		return { x: a.left - b.left + a.width / 2, y: a.top - b.top + a.height / 2 };
	}

	function fly(d: Deal) {
		const from = centre(d.maker);
		const to = centre(d.taker);
		if (!from || !to) return;
		const order = kindOrder(kinds);
		const out: Sprite[] = [];
		const add = (bag: Deal['gave'], a: typeof from, b: typeof from, side: string) => {
			let i = 0;
			for (const [kind, n] of bagEntries(bag, order)) {
				for (let k = 0; k < n; k++, i++) {
					const jitter = (i % 3) * 9 - 9;
					out.push({ key: `${d.id}-${side}-${i}`, kind, x: a.x + jitter, y: a.y + jitter, dx: b.x - a.x, dy: b.y - a.y, delay: i * 70 });
				}
			}
		};
		add(d.gave, from, to, 'g');
		add(d.got, to, from, 'r');
		sprites = [...sprites, ...out];
		const t = setTimeout(() => {
			sprites = sprites.filter((s) => !s.key.startsWith(`${d.id}-`));
			timers.delete(t);
		}, 1600 + out.length * 70);
		timers.add(t);
	}

	$effect(() => {
		const list = deals;
		const last = list.reduce((m, d) => Math.max(m, d.id), 0);
		if (seen == null || last < seen) {
			seen = last;
			return;
		}
		if (prefersReducedMotion.current) {
			seen = last;
			return;
		}
		for (const d of list) if (d.id > seen) fly(d);
		seen = last;
	});

	onDestroy(() => {
		for (const t of timers) clearTimeout(t);
	});
</script>

<div class="flights" aria-hidden="true">
	{#each sprites as s (s.key)}
		<span class="sprite" style:left="{s.x}px" style:top="{s.y}px" style:--dx="{s.dx}px" style:--dy="{s.dy}px" style:animation-delay="{s.delay}ms">
			<Token kind={s.kind} color={kindColor(kinds, s.kind)} size={20} />
		</span>
	{/each}
</div>

<style>
	.flights {
		position: absolute;
		inset: 0;
		pointer-events: none;
		z-index: 15;
		overflow: hidden;
	}
	.sprite {
		position: absolute;
		margin: -10px 0 0 -10px;
		filter: drop-shadow(0 2px 6px rgba(0, 0, 0, 0.6));
		opacity: 0;
		animation: fly 1.1s cubic-bezier(0.5, 0, 0.3, 1) forwards;
	}
	@keyframes fly {
		0% {
			opacity: 0;
			transform: translate(0, 0) scale(0.6);
		}
		12% {
			opacity: 1;
			transform: translate(calc(var(--dx) * 0.04), calc(var(--dy) * 0.04 - 14px)) scale(1.25);
		}
		88% {
			opacity: 1;
			transform: translate(var(--dx), var(--dy)) scale(1);
		}
		100% {
			opacity: 0;
			transform: translate(var(--dx), var(--dy)) scale(0.6);
		}
	}
</style>
