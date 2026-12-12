<script lang="ts">
	// A short confetti burst on a canvas laid over its parent, for a win. Cheap: a few hundred
	// rectangles for under three seconds, then the loop stops. Nothing happens with reduced motion.
	import { onDestroy } from 'svelte';
	import { prefersReducedMotion } from 'svelte/motion';
	import { SEAT_SLOTS } from './seats.ts';

	let { fire = 0, count = 180 }: { /** Raise it to fire a burst. */ fire?: number; count?: number } = $props();

	let canvas: HTMLCanvasElement | undefined = $state();
	let frame = 0;
	let last = 0;

	interface Bit {
		x: number;
		y: number;
		vx: number;
		vy: number;
		r: number;
		vr: number;
		w: number;
		h: number;
		color: string;
	}

	function burst() {
		const el = canvas;
		if (!el || prefersReducedMotion.current) return;
		const rect = el.getBoundingClientRect();
		const dpr = Math.min(2, window.devicePixelRatio || 1);
		el.width = rect.width * dpr;
		el.height = rect.height * dpr;
		const ctx = el.getContext('2d');
		if (!ctx) return;
		ctx.scale(dpr, dpr);
		const style = getComputedStyle(el);
		const colors = [...Array.from({ length: SEAT_SLOTS }, (_, i) => style.getPropertyValue(`--seat-${i}`).trim()), style.getPropertyValue('--gold').trim()].filter(Boolean);
		const bits: Bit[] = Array.from({ length: count }, (_, i) => {
			const fromLeft = i % 2 === 0;
			const angle = (fromLeft ? -60 : -120) * (Math.PI / 180) + (Math.random() - 0.5) * 0.9;
			const speed = 7 + Math.random() * 9;
			return {
				x: fromLeft ? rect.width * 0.1 : rect.width * 0.9,
				y: rect.height * 0.75,
				vx: Math.cos(angle) * speed,
				vy: Math.sin(angle) * speed,
				r: Math.random() * Math.PI,
				vr: (Math.random() - 0.5) * 0.4,
				w: 5 + Math.random() * 6,
				h: 3 + Math.random() * 4,
				color: colors[i % colors.length] || '#f5c542'
			};
		});
		const start = performance.now();
		cancelAnimationFrame(frame);
		const step = (now: number) => {
			const t = now - start;
			ctx.clearRect(0, 0, rect.width, rect.height);
			const fade = t > 2000 ? Math.max(0, 1 - (t - 2000) / 800) : 1;
			ctx.globalAlpha = fade;
			for (const b of bits) {
				b.vy += 0.25;
				b.vx *= 0.99;
				b.x += b.vx;
				b.y += b.vy;
				b.r += b.vr;
				ctx.save();
				ctx.translate(b.x, b.y);
				ctx.rotate(b.r);
				ctx.fillStyle = b.color;
				ctx.fillRect(-b.w / 2, -b.h / 2, b.w, b.h * Math.abs(Math.cos(b.r * 2)));
				ctx.restore();
			}
			if (t < 2800) frame = requestAnimationFrame(step);
			else ctx.clearRect(0, 0, rect.width, rect.height);
		};
		frame = requestAnimationFrame(step);
	}

	$effect(() => {
		if (fire > last) {
			last = fire;
			burst();
		}
	});
	onDestroy(() => cancelAnimationFrame(frame));
</script>

<canvas class="confetti" bind:this={canvas} aria-hidden="true"></canvas>

<style>
	.confetti {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		pointer-events: none;
		z-index: 25;
	}
</style>
