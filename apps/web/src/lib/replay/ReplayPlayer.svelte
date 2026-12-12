<script lang="ts">
	// Plays a match's recorded feed through the live view: play and pause, speeds from 1× to 16×,
	// a scrubber with markers at the moments that matter, keyboard control (space, arrows,
	// Home/End), and a link to the current moment. Works for arena and module games alike, since
	// both are just feed messages through the same reducer.
	import { onDestroy, untrack } from 'svelte';
	import { admin, describeFailure, getReplay } from '../api/client.ts';
	import type { GameInfo, MatchView } from '../api/types.ts';
	import ErrorBox from '../components/ErrorBox.svelte';
	import Icon from '../components/Icon.svelte';
	import Loading from '../components/Loading.svelte';
	import { toast } from '../components/toast.ts';
	import { makeAct } from '../games/act.ts';
	import LiveView from '../live/LiveView.svelte';
	import { showClock } from '../show/format.ts';
	import { parseReplay, replayMarkers, SPEEDS, type Marker } from './replay.ts';
	import { ReplayFeed } from './replay.svelte.ts';

	let {
		match,
		game = null,
		organizer = false,
		adminKey = null,
		start = 0,
		speed = 1,
		autoplay = false,
		adminTier = false,
		broadcast = false,
		at = $bindable(null)
	}: {
		match: MatchView;
		game?: GameInfo | null;
		/** Offers the admin-tier recording. */
		organizer?: boolean;
		adminKey?: string | null;
		start?: number;
		speed?: number;
		autoplay?: boolean;
		adminTier?: boolean;
		broadcast?: boolean;
		/** The match as it stood at the moment being played, for a page header around the player. */
		at?: MatchView | null;
	} = $props();

	const uid = $props.id();
	// svelte-ignore state_referenced_locally
	let tier = $state<'public' | 'admin'>(adminTier && organizer ? 'admin' : 'public');
	let feed = $state.raw<ReplayFeed | null>(null);
	let markers = $state<Marker[]>([]);
	let error = $state<unknown>(null);
	let loading = $state(true);

	async function load(which: 'public' | 'admin', at: number, rate: number, play: boolean) {
		loading = true;
		error = null;
		try {
			const text = which === 'admin' ? await admin.replay(adminKey, match.id) : await getReplay(match.id);
			const file = parseReplay(text);
			feed?.destroy();
			feed = new ReplayFeed(file, { t: at, speed: rate, autoplay: play });
			markers = replayMarkers(file);
		} catch (e) {
			error = e;
		} finally {
			loading = false;
		}
	}

	// svelte-ignore state_referenced_locally
	load(tier, start, speed, autoplay);
	onDestroy(() => feed?.destroy());

	function switchTier(next: 'public' | 'admin') {
		if (next === tier) return;
		// Before the first tier has loaded, keep what the link asked for.
		const at = feed?.position ?? start;
		const playing = feed?.playing ?? autoplay;
		tier = next;
		load(next, at, feed?.speed ?? speed, playing);
	}

	// The organizer check usually answers after the player has started on the public tier: a link
	// that asked for the admin tier switches once it does, from where playback has got to.
	// svelte-ignore state_referenced_locally
	let wantsAdmin = adminTier;
	$effect(() => {
		if (wantsAdmin && organizer) {
			wantsAdmin = false;
			untrack(() => switchTier('admin'));
		}
	});

	function key(event: KeyboardEvent) {
		if (!feed || broadcast) return;
		const target = event.target as HTMLElement | null;
		if (target && (target.closest('input:not([type=range]), textarea, select, [contenteditable]') || target.getAttribute('role') === 'tab')) return;
		const step = event.shiftKey ? 30_000 : 5_000;
		if (event.key === ' ' || event.key === 'k') feed.toggle();
		else if (event.key === 'ArrowRight' || event.key === 'l') feed.skip(step);
		else if (event.key === 'ArrowLeft' || event.key === 'j') feed.skip(-step);
		else if (event.key === 'Home') feed.seek(0);
		else if (event.key === 'End') feed.seek(feed.duration);
		else if (/^[1-5]$/.test(event.key)) feed.setSpeed(SPEEDS[Number(event.key) - 1]);
		else return;
		event.preventDefault();
	}

	async function copyLink() {
		if (!feed) return;
		const url = new URL(window.location.href);
		url.searchParams.set('replay', '1');
		url.searchParams.set('t', String(Math.floor(feed.position / 1000)));
		url.searchParams.set('speed', String(feed.speed));
		try {
			await navigator.clipboard.writeText(url.toString());
			toast('Link to this moment copied.', 'good', 2500);
		} catch (e) {
			toast(describeFailure(e));
		}
	}

	const replayed = $derived(feed?.data.match ?? match);
	$effect(() => {
		at = replayed;
	});
	const act = $derived(makeAct(match.id, null, { replay: true }));
</script>

<svelte:window onkeydown={key} />

{#if error}
	<ErrorBox {error} title="Could not load the replay" retry={() => load(tier, 0, 1, false)} />
{:else if loading || !feed}
	<Loading label="Loading the replay…" />
{:else}
	<div class={['player', { broadcast }]}>
		{#if !broadcast}
			<div class="controls" role="group" aria-label="Replay controls">
				<button class="play primary" onclick={() => feed?.toggle()} aria-label={feed.playing ? 'Pause' : 'Play'} aria-keyshortcuts="Space">
					<Icon name={feed.playing ? 'pause' : 'play'} size={18} />
				</button>
				<span class="time num" aria-live="off">{showClock(feed.position)} <span class="muted">/ {showClock(feed.duration)}</span></span>
				<div class="scrub">
					<input
						id="{uid}-scrub"
						type="range"
						min="0"
						max={feed.duration}
						step="100"
						value={feed.position}
						aria-label="Position in the replay"
						aria-valuetext="{showClock(feed.position)} of {showClock(feed.duration)}"
						oninput={(e) => feed?.seek(Number(e.currentTarget.value))}
						style:--p="{(feed.position / Math.max(1, feed.duration)) * 100}%"
					/>
					<ol class="marks" aria-label="Moments">
						{#each markers as m, i (i)}
							<li style:left="{(m.t / Math.max(1, feed.duration)) * 100}%">
								<button class={['mark', m.kind]} title="{showClock(m.t)} · {m.label}" aria-label="Jump to {showClock(m.t)}: {m.label}" onclick={() => feed?.seek(Math.max(0, m.t - 1500))}></button>
							</li>
						{/each}
					</ol>
				</div>
				<div class="speeds" role="radiogroup" aria-label="Speed">
					{#each SPEEDS as s (s)}
						<button role="radio" aria-checked={feed.speed === s} class={['small', { on: feed.speed === s }]} onclick={() => feed?.setSpeed(s)}>{s}×</button>
					{/each}
				</div>
				{#if organizer}
					<div class="speeds" role="radiogroup" aria-label="Recording tier">
						<button role="radio" aria-checked={tier === 'public'} class={['small', { on: tier === 'public' }]} onclick={() => switchTier('public')}>Public</button>
						<button role="radio" aria-checked={tier === 'admin'} class={['small', { on: tier === 'admin' }]} onclick={() => switchTier('admin')}><Icon name="eye" size={13} /> Admin</button>
					</div>
				{/if}
				<button class="ghost small" onclick={copyLink} title="Copy a link to this moment"><Icon name="copy" size={14} /> Link</button>
			</div>
			<p class="tiny muted keys">Space plays and pauses · ← → skip 5 s (with Shift, 30 s) · 1–5 pick a speed · replays are read-only</p>
		{/if}
		<LiveView {feed} match={replayed} {game} {act} replay rate={feed.playing ? feed.speed : 0} showStatus={false} {broadcast} />
	</div>
{/if}

<style>
	.player {
		display: grid;
		gap: 0.6rem;
	}
	.broadcast {
		height: 100%;
		min-height: 0;
		grid-template-rows: minmax(0, 1fr);
	}
	.controls {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		flex-wrap: wrap;
		padding: 0.5rem 0.7rem;
		border-radius: var(--radius);
		background: var(--surface);
		border: 1px solid var(--border);
		position: sticky;
		top: 0.5rem;
		z-index: 30;
		box-shadow: var(--shadow);
	}
	.play {
		width: 2.6rem;
		height: 2.6rem;
		border-radius: 50%;
		padding: 0;
	}
	.time {
		font-weight: 650;
		min-width: 7.5rem;
	}
	.scrub {
		position: relative;
		flex: 1 1 16rem;
		min-width: 12rem;
		height: 2rem;
		display: grid;
		align-items: center;
	}
	.scrub input {
		width: 100%;
		appearance: none;
		height: 6px;
		border-radius: 3px;
		background: linear-gradient(90deg, var(--accent) var(--p), var(--surface-3) var(--p));
		margin: 0;
	}
	.scrub input::-webkit-slider-thumb {
		appearance: none;
		width: 16px;
		height: 16px;
		border-radius: 50%;
		background: var(--text);
		border: 3px solid var(--accent);
		cursor: pointer;
	}
	.scrub input::-moz-range-thumb {
		width: 12px;
		height: 12px;
		border-radius: 50%;
		background: var(--text);
		border: 3px solid var(--accent);
	}
	.marks {
		list-style: none;
		margin: 0;
		padding: 0;
		position: absolute;
		inset: 0;
		pointer-events: none;
	}
	.marks li {
		position: absolute;
		top: 0;
		transform: translateX(-50%);
	}
	.mark {
		pointer-events: auto;
		min-height: 0;
		width: 9px;
		height: 9px;
		padding: 0;
		border: 2px solid var(--surface);
		border-radius: 50%;
		background: var(--accent);
	}
	.mark.eliminated {
		background: var(--bad);
	}
	.mark.winner {
		background: var(--gold);
		width: 12px;
		height: 12px;
	}
	.mark.info {
		background: var(--text-3);
	}
	.speeds {
		display: inline-flex;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-sm);
		overflow: hidden;
	}
	.speeds button {
		border: none;
		border-radius: 0;
		background: transparent;
		font-variant-numeric: tabular-nums;
	}
	.speeds button.on {
		background: var(--accent);
		color: var(--accent-ink);
	}
	.keys {
		margin: 0;
	}
</style>
