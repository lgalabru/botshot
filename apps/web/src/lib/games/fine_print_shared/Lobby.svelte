<script lang="ts">
	// Before the match: the format in three lines and its shape (heats, windows, copies), every
	// seat's posted prompt in full with numbered lines, and the house text every model reads before
	// the prompt. Prompts are public the moment they are posted, so all of them are shown.
	import type { ModuleEntry } from '../../api/types.ts';
	import HouseText from '../../components/HouseText.svelte';
	import { showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { assignSeats, seatColor } from '../../show/seats.ts';
	import type { LobbyProps } from '../types.ts';
	import { fit } from './fit.ts';
	import { bytesText, chips, numbered, readSettings } from './view.ts';
	import { utf8Length } from '../../bytes.ts';

	let { match, game }: LobbyProps = $props();

	const settings = $derived(readSettings(match.settings));
	const seats = $derived(match.seats.filter((s) => s.kind !== 'baseline'));
	$effect(() => assignSeats(seats.map((s) => s.id)));
	const entryOf = (id: string) => match.entries.filter((e) => e.seat_id === id && e.kind === 'module').at(-1) as ModuleEntry | undefined;
	const houseText = $derived(game?.entry?.text?.house_text ?? null);
	const houseLabel = (id: string) => game?.house.find((h) => h.id === id);
	const length = $derived(settings.opening_ms + settings.heats * settings.heat_ms + Math.max(0, settings.heats - 1) * settings.window_ms);
	const words: Record<string, string> = {
		draft: 'The organizer is setting this match up.',
		registration: 'Teams are posting their prompts. Every prompt is public the moment it is posted.',
		locked: 'Prompts are locked for heat 1. The match starts when the organizer starts the clock.'
	};
	const dense = $derived(seats.length > 6);
</script>

<section class={['lobby', { dense }]} style:--fp="#4fb3a0">
	<header class="hero">
		<div class="eyebrow">Format {game?.number ?? 7} · {game?.name ?? 'Fine Print'}</div>
		<h2>{game?.tagline || 'The whole entry is a prompt. Everyone can read it.'}</h2>
		<p>{words[match.phase] ?? ''}</p>
		<ul class="shape num">
			<li><b>{settings.heats}</b> heats of {showClock(settings.heat_ms)}</li>
			<li><b>{Math.max(0, settings.heats - 1)}</b> rewrite {settings.heats - 1 === 1 ? 'window' : 'windows'} of {showClock(settings.window_ms)}</li>
			<li><b>{settings.copies}</b> {settings.copies === 1 ? 'copy' : 'copies'} of every prompt in one book</li>
			<li><b>{seats.length}</b> seats · about {showClock(length)}</li>
			<li>crowd lines from <b>{chips(settings.line_fee)}</b> chips</li>
		</ul>
	</header>

	<div class="cols">
		<section class="prompts" aria-label="The prompts">
			{#each seats as s (s.id)}
				{@const e = entryOf(s.id)}
				{@const house = e?.house_id ? houseLabel(e.house_id) : null}
				<article class="pc" style:--c={seatColor(s.id)}>
					<header>
						<SeatAvatar seatId={s.id} size={24} />
						<b class="nm" dir="auto" title={s.name}>{s.name}</b>
						<span class="meta num">{#if e?.text}{bytesText(utf8Length(e.text))}{:else if house}house{/if}</span>
					</header>
					<div class="box">
						<div class="inner" use:fit={{ max: 15, min: 8.5, key: [e?.text, dense] }}>
							{#if e?.text}
								<ol class="lines">
									{#each numbered(e.text) as l (l.no)}<li><span class="no num">{l.no}</span><span class="t" dir="auto">{l.text || ' '}</span></li>{/each}
								</ol>
							{:else if house}
								<p class="house"><b>{house.label}</b> · {house.description}</p>
							{:else}
								<p class="none">{e ? (e.summary ?? 'Entered') : 'No prompt yet.'}</p>
							{/if}
						</div>
					</div>
				</article>
			{:else}
				<p class="none">No seats yet.</p>
			{/each}
		</section>

		{#if houseText}
			<aside class="ht">
				<HouseText text={houseText} open title="The house text: every model reads this, then the prompt" />
			</aside>
		{/if}
	</div>
</section>

<style>
	.lobby {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.9rem;
		height: 100%;
		min-height: 34rem;
		box-sizing: border-box;
		padding: 1.2rem 1.4rem;
		background: radial-gradient(60% 60% at 0% 0%, color-mix(in srgb, var(--fp) 13%, transparent), transparent 70%), var(--stage-bg);
		border-radius: var(--radius);
		container: fplobby / inline-size;
	}
	.eyebrow {
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.18em;
		text-transform: uppercase;
		color: var(--fp);
	}
	h2 {
		margin: 0.2rem 0 0.1rem;
		font-family: var(--display);
		font-size: clamp(1.5rem, 2.6vw, 2.3rem);
		font-weight: 900;
		line-height: 1.1;
	}
	.hero p {
		margin: 0;
		color: var(--text-2);
	}
	.shape {
		list-style: none;
		margin: 0.6rem 0 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}
	.shape li {
		padding: 0.25rem 0.6rem;
		border-radius: 999px;
		background: var(--surface);
		border: 1px solid var(--border);
		font-size: 0.88rem;
		color: var(--text-2);
	}
	.shape b {
		color: var(--text);
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 26rem);
		gap: 1rem;
		min-height: 0;
	}
	.prompts {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 20rem), 1fr));
		grid-auto-rows: minmax(9rem, 1fr);
		gap: 0.7rem;
		min-height: 0;
	}
	.pc {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		min-height: 0;
		min-width: 0;
		border-radius: var(--radius);
		background: var(--surface);
		border: 1px solid var(--border);
		border-top: 3px solid var(--c);
		overflow: hidden;
	}
	.pc header {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.45rem;
		padding: 0.4rem 0.6rem;
		background: color-mix(in srgb, var(--c) 9%, transparent);
	}
	.nm {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-family: var(--display);
	}
	.meta {
		font-size: 0.78rem;
		color: var(--text-2);
		white-space: nowrap;
	}
	.box {
		min-height: 0;
		overflow: hidden;
		padding: 0.4rem 0.6rem 0.5rem 0.3rem;
	}
	.inner {
		line-height: 1.3;
	}
	.lines {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.12em;
	}
	.lines li {
		display: grid;
		grid-template-columns: 1.5em minmax(0, 1fr);
		gap: 0.4em;
		align-items: baseline;
	}
	.no {
		text-align: right;
		font-size: 0.72em;
		font-weight: 800;
		color: var(--text-3);
	}
	.t {
		min-width: 0;
		overflow-wrap: anywhere;
		word-break: break-word;
		unicode-bidi: plaintext;
		white-space: pre-wrap;
	}
	.house,
	.none {
		margin: 0;
		color: var(--text-2);
		padding-left: 0.3rem;
	}
	.ht {
		min-height: 0;
		overflow: auto;
	}
	/* The broadcast cannot scroll: the house text fades out where the frame ends. */
	:global(.broadcast) .ht {
		overflow: hidden;
		mask-image: linear-gradient(to bottom, #000 82%, transparent);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	@container fplobby (max-width: 900px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.box:global([data-cut]) {
		mask-image: linear-gradient(to bottom, #000 calc(100% - 2.2rem), transparent);
	}
	@media (prefers-reduced-motion: reduce) {
		:global([data-fit]),
		:global([data-fit] *) {
			transition: none !important;
		}
	}
</style>
