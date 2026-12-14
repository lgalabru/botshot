<script lang="ts">
	// One recorded run: its poster, how it came out, what happened in it, how long it took, and
	// the ways to watch it. The story comes from the run's harness summary (stories.svelte.ts);
	// a side match the harness played beside a run says what it checked instead.
	import { mediaUrl } from '../api/client.ts';
	import type { MatchSummary } from '../api/types.ts';
	import Icon from '../components/Icon.svelte';
	import { ago } from '../format.ts';
	import { gameMeta } from '../games/meta.ts';
	import { showClock } from '../show/format.ts';
	import { posterOf, runSeconds, sideNote, videoOf } from './runs.ts';

	let { run, headline = null, story = null }: { run: MatchSummary; headline?: string | null; story?: string[] | null } = $props();

	const meta = $derived(gameMeta(run.game));
	const poster = $derived(posterOf(run));
	const video = $derived(videoOf(run));
	const seconds = $derived(runSeconds(run));
	const side = $derived(sideNote(run));
</script>

<article class="run" style:--game={meta?.accent ?? 'var(--accent)'}>
	<a class="thumb" href={`/watch/${run.id}`} aria-label={`Open ${run.name}`}>
		{#if poster}
			<img src={mediaUrl(run.id, poster.name)} alt="" loading="lazy" width="320" height="180" />
		{:else if meta}
			<svg viewBox="0 0 24 24" width="56" height="56" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html meta.glyph}</svg>
		{/if}
		{#if seconds}<span class="dur" aria-label={`${seconds} seconds long`}>{showClock(seconds * 1000)}</span>{/if}
	</a>
	<div class="body">
		<div class="name" title={run.name}>{run.name}</div>
		<div class="headline">{headline ?? (run.phase === 'finished' ? 'Finished' : run.phase)}</div>
		{#if story?.length}
			<p class="story">{story.join(' ')}</p>
		{:else if side}
			<p class="story side">{side}</p>
		{/if}
		<div class="tiny muted">{run.seats} seats · {ago(run.created_at)}</div>
		<div class="row actions">
			{#if run.has_replay}
				<a class="button small primary" href={`/watch/${run.id}?replay=1&autoplay=1`}><Icon name="play" size={14} /> Replay</a>
			{/if}
			{#if video}
				<a class="button small" href={`/watch/${run.id}?tab=recording`}><Icon name="eye" size={14} /> Recording</a>
			{/if}
			{#if !run.has_replay && !video}<a class="button small" href={`/watch/${run.id}`}>Open</a>{/if}
		</div>
	</div>
</article>

<style>
	.run {
		display: grid;
		grid-template-rows: auto 1fr;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--radius);
		overflow: hidden;
		transition: border-color 0.15s, transform 0.15s;
	}
	.run:hover {
		border-color: var(--game);
	}
	.thumb {
		position: relative;
		display: grid;
		place-items: center;
		aspect-ratio: 16 / 9;
		background:
			radial-gradient(120% 90% at 20% 0%, color-mix(in srgb, var(--game) 28%, transparent), transparent 60%),
			var(--stage-bg);
		color: var(--game);
		border-bottom: 3px solid var(--game);
	}
	.thumb img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.dur {
		position: absolute;
		right: 0.5rem;
		bottom: 0.45rem;
		padding: 0.05rem 0.4rem;
		border-radius: 4px;
		background: rgb(0 0 0 / 0.72);
		color: #fff;
		font: 600 0.75rem/1.4 var(--mono);
		font-variant-numeric: tabular-nums;
	}
	.body {
		display: grid;
		gap: 0.2rem;
		padding: 0.7rem 0.85rem 0.85rem;
		align-content: start;
	}
	.name {
		font-weight: 700;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.headline {
		font-size: 0.9rem;
		color: var(--text-2);
	}
	.story {
		margin: 0.35rem 0 0.15rem;
		font-size: 0.86rem;
		line-height: 1.45;
		color: var(--text);
	}
	.story.side {
		color: var(--text-2);
		font-style: italic;
	}
	.actions {
		margin-top: 0.45rem;
		gap: 0.4rem;
	}
	@media (prefers-reduced-motion: reduce) {
		.run {
			transition: none;
		}
	}
</style>
