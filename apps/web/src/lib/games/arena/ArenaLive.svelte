<script lang="ts">
	// Fine Print and Stop Hunt in the registry: their live views are drawn from the feed's arena
	// state (`tick`/`event`), not a doc. On top they get the show kit's treatment: where the stage
	// is, a countdown to its end, and banners for stage starts and knockouts.
	import { onDestroy } from 'svelte';
	import FinePrintLive from '../../live/FinePrintLive.svelte';
	import { secondsLeft } from '../../live/model.ts';
	import StopHuntLive from '../../live/StopHuntLive.svelte';
	import Banner from '../../show/Banner.svelte';
	import Countdown from '../../show/Countdown.svelte';
	import { arenaMoment, freshMoments } from '../../show/moments.ts';
	import StageStrip from '../../show/StageStrip.svelte';
	import type { LiveProps } from '../types.ts';

	let { match, feed, viewer, seatName, rate, broadcast }: LiveProps = $props();

	const live = $derived(feed.live);
	let now = $state(Date.now());
	const timer = setInterval(() => (now = Date.now()), 500);
	onDestroy(() => clearInterval(timer));

	let banner: ReturnType<typeof Banner> | undefined = $state();
	let seen: number | null = null;
	$effect(() => {
		const list = feed.events;
		const last = list.length ? list[list.length - 1].id : 0;
		if (seen == null || last < seen) {
			if (seen != null) banner?.clear();
			seen = last;
			return;
		}
		for (const m of freshMoments(list, seen, (e) => arenaMoment(e, seatName))) banner?.push(m);
		seen = last;
	});

	const leftMs = $derived.by(() => {
		if (!live) return null;
		if (live.resumes_at) return Math.max(0, Date.parse(live.resumes_at) - now);
		if (!live.steps) return null;
		return secondsLeft(live.step, live.steps, live.step_ms) * 1000;
	});
	const names = $derived(match.bracket?.rounds.map((r) => r.label) ?? []);
</script>

{#if live}
	<div class={['arena', { broadcast }]}>
		<div class="strip">
			<StageStrip count={match.stage_count} current={live.stage} label={match.stage_label} phase={live.segment_label} {names} finished={match.phase === 'finished'} />
			<Countdown ms={leftMs} label={live.resumes_at ? 'break' : live.segment} size={broadcast ? 96 : 72} running={match.phase !== 'paused'} rate={live.resumes_at ? 1 : rate} />
		</div>
		<div class="body">
			{#if match.game === 'fine_print'}
				<FinePrintLive {live} events={feed.events} {match} version={feed.version} epoch={feed.epoch} mySeatId={viewer.seat_id} />
			{:else}
				<StopHuntLive {live} events={feed.events} {match} version={feed.version} epoch={feed.epoch} {now} mySeatId={viewer.seat_id} />
			{/if}
		</div>
		<Banner bind:this={banner} />
	</div>
{/if}

<style>
	.arena {
		position: relative;
		display: grid;
		gap: 0.75rem;
	}
	.strip {
		display: flex;
		align-items: center;
		gap: 1rem;
		padding: 0.6rem 0.9rem;
		border-radius: var(--radius);
		background: var(--stage-bg);
		border: 1px solid var(--stage-line);
	}
	.strip > :global(:first-child) {
		flex: 1;
	}
	.broadcast {
		height: 100%;
		padding: 1rem 1.25rem;
		background: var(--bg);
		overflow: hidden;
		align-content: start;
	}
</style>
