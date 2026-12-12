<script lang="ts" module>
	export interface ChatMessage {
		id: number;
		seat_id: string | null;
		from: string;
		text: string;
		at_ms?: number | null;
		/** A short label after the text: a game's verdict on the line ("bluff", "true"). */
		tag?: { label: string; tone: 'good' | 'bad' | 'info' } | null;
	}
</script>

<script lang="ts">
	// Chat bubbles in seat colours, newest at the bottom. It follows new messages unless the reader
	// has scrolled up to read older ones.
	import { prefersReducedMotion } from 'svelte/motion';
	import { fly } from 'svelte/transition';
	import { showClock } from './format.ts';
	import SeatAvatar from './SeatAvatar.svelte';
	import { seatColor } from './seats.ts';

	let {
		messages,
		mySeatId = null,
		limit = 80,
		label = 'Table chat'
	}: { messages: ChatMessage[]; mySeatId?: string | null; limit?: number; label?: string } = $props();

	let box: HTMLOListElement | undefined = $state();
	let stick = true;
	const shown = $derived(messages.slice(-limit));

	$effect(() => {
		void shown.length;
		const el = box;
		if (el && stick) queueMicrotask(() => (el.scrollTop = el.scrollHeight));
	});

	function onscroll() {
		if (!box) return;
		stick = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
	}
</script>

<ol class="chat" bind:this={box} {onscroll} aria-label={label} aria-live="polite" aria-relevant="additions">
	{#each shown as m (m.id)}
		<li class={['msg', { me: m.seat_id != null && m.seat_id === mySeatId, house: m.seat_id == null }]} style:--c={seatColor(m.seat_id)} in:fly={{ y: 12, duration: prefersReducedMotion.current ? 0 : 200 }}>
			{#if m.seat_id}<SeatAvatar seatId={m.seat_id} size={24} />{:else}<span class="dot" aria-hidden="true"></span>{/if}
			<div class="bubble">
				<div class="from">{m.from}{#if m.at_ms != null}<time>{showClock(m.at_ms)}</time>{/if}</div>
				<div class="text">{m.text}{#if m.tag}<span class={['tag', m.tag.tone]}>{m.tag.label}</span>{/if}</div>
			</div>
		</li>
	{:else}
		<li class="empty">The table is quiet.</li>
	{/each}
</ol>

<style>
	.chat {
		list-style: none;
		margin: 0;
		padding: 0.25rem;
		display: grid;
		gap: 0.45rem;
		align-content: start;
		overflow-y: auto;
		max-height: 100%;
		min-height: 0;
	}
	.msg {
		display: flex;
		gap: 0.45rem;
		align-items: flex-end;
		max-width: 92%;
	}
	.msg.me {
		flex-direction: row-reverse;
		margin-left: auto;
	}
	.bubble {
		background: color-mix(in srgb, var(--c) 14%, var(--surface-2));
		border: 1px solid color-mix(in srgb, var(--c) 35%, transparent);
		border-radius: 12px 12px 12px 4px;
		padding: 0.35rem 0.6rem 0.4rem;
		min-width: 0;
	}
	.me .bubble {
		border-radius: 12px 12px 4px 12px;
	}
	.from {
		font-size: 0.72rem;
		font-weight: 750;
		color: color-mix(in srgb, var(--c) 75%, var(--text));
		display: flex;
		gap: 0.5rem;
		justify-content: space-between;
	}
	time {
		font-weight: 500;
		color: var(--text-3);
		font-variant-numeric: tabular-nums;
	}
	.text {
		font-size: 0.9rem;
		overflow-wrap: anywhere;
	}
	.text .tag {
		display: inline-block;
		margin-left: 0.4rem;
		padding: 0 0.35rem;
		border-radius: 4px;
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		vertical-align: 1px;
		color: #fff;
		background: var(--text-3);
	}
	.text .tag.bad {
		background: var(--bad);
	}
	.text .tag.good {
		background: color-mix(in srgb, var(--up) 75%, #000);
	}
	.text .tag.info {
		background: var(--info);
	}
	.house .bubble {
		background: var(--surface-2);
		border-style: dashed;
	}
	.dot {
		width: 24px;
		height: 24px;
		flex: none;
		border-radius: 50%;
		background: var(--surface-3);
	}
	.empty {
		color: var(--text-3);
		font-size: 0.85rem;
		padding: 0.5rem;
	}
</style>
