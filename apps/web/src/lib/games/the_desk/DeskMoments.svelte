<script lang="ts">
	// The Desk's banners: lead changes, gaps that move a desk's worth, blow-outs, walkouts, a
	// person taking or giving back a desk, the stage's result and the champion. Like the shared
	// Moments, history is not replayed: only what arrives after the view opens. A gap's banner
	// waits for the worth series to print past the reopening, so it is checked whenever the
	// series grows, not only when events arrive; the queue drops repeats by id.
	import type { DocEvent } from '../../api/types.ts';
	import Banner from '../../show/Banner.svelte';
	import Confetti from '../../show/Confetti.svelte';
	import type { Moment } from '../../show/moments.ts';
	import type { Desk } from './types.ts';
	import { deskMoments, type MomentContext } from './view.ts';

	let { events, lines, ctx }: { events: DocEvent[]; lines: Map<Desk, [number, number][]>; ctx: MomentContext } = $props();

	let banner: ReturnType<typeof Banner> | undefined = $state();
	let fire = $state(0);
	let base: number | null = null;
	let baseStage: number | null = null;

	$effect(() => {
		const list = events;
		const last = list.length ? list[list.length - 1].id : 0;
		if (base != null && baseStage != null && ctx.stage !== baseStage) {
			// A new stage seen live: its start banner shows.
			banner?.clear();
			base = 0;
		}
		baseStage = ctx.stage;
		if (base == null || last < base) {
			if (base != null) banner?.clear();
			base = last;
			return;
		}
		for (const m of deskMoments(list, base, lines, ctx)) banner?.push(m);
	});

	function onshow(m: Moment) {
		if (m.kind === 'winner') fire += 1;
	}
</script>

<Banner bind:this={banner} {onshow} />
<Confetti {fire} />
