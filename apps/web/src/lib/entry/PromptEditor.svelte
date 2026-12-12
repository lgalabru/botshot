<script lang="ts">
	import { describeFailure } from '../api/client.ts';
	import { byteBudget } from '../bytes.ts';

	let {
		cap,
		initial = '',
		submitLabel = 'Submit prompt',
		onsubmit,
		label = 'Your prompt'
	}: {
		cap: number;
		initial?: string;
		submitLabel?: string;
		onsubmit: (text: string) => Promise<void>;
		label?: string;
	} = $props();

	// The box starts from the prompt in force and is then the writer's own draft.
	// svelte-ignore state_referenced_locally
	let text = $state(initial);
	let sending = $state(false);
	let error = $state<string | null>(null);
	let sent = $state(false);
	const uid = $props.id();

	const budget = $derived(byteBudget(text, cap));
	const empty = $derived(text.trim() === '');
	const unchanged = $derived(text === initial && initial !== '');

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (budget.over || empty) return;
		sending = true;
		error = null;
		sent = false;
		try {
			await onsubmit(text);
			sent = true;
		} catch (e) {
			error = describeFailure(e);
		} finally {
			sending = false;
		}
	}
</script>

<form class="editor" onsubmit={submit}>
	<label for="{uid}-text">{label}</label>
	<textarea
		id="{uid}-text"
		bind:value={text}
		rows="9"
		spellcheck="true"
		aria-invalid={budget.over}
		aria-describedby="{uid}-count"
		oninput={() => (sent = false)}
	></textarea>
	<div class="foot">
		<div id="{uid}-count" class={['count', { over: budget.over, near: budget.near }]} aria-live="polite">
			<span class="num"><strong>{budget.used}</strong> / {cap} bytes</span>
			{#if budget.over}
				<span>· {-budget.left} over the cap</span>
			{:else}
				<span class="muted">· {budget.left} left</span>
			{/if}
		</div>
		<button class="primary" type="submit" disabled={sending || budget.over || empty || unchanged}>
			{sending ? 'Sending…' : submitLabel}
		</button>
	</div>
	<div class="meter" aria-hidden="true"><div class={{ over: budget.over, near: budget.near }} style:width={`${Math.min(100, (budget.used / cap) * 100)}%`}></div></div>
	<p class="tiny muted">Bytes of UTF-8, not characters: most accented letters are two bytes and an emoji is four.</p>
	{#if error}<div class="notice bad small" role="alert">{error}</div>{/if}
	{#if sent}<div class="notice good small" role="status">Saved. Prompts are public from the moment they are submitted.</div>{/if}
</form>

<style>
	.editor {
		display: grid;
		gap: 0.4rem;
	}
	textarea {
		font-family: var(--mono);
		font-size: 0.9rem;
	}
	.foot {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 0.5rem;
		flex-wrap: wrap;
	}
	.count {
		font-size: 0.9rem;
	}
	.count.near {
		color: var(--warn);
	}
	.count.over {
		color: var(--bad);
		font-weight: 650;
	}
	.meter {
		height: 4px;
		background: var(--surface-3);
		border-radius: 2px;
		overflow: hidden;
	}
	.meter div {
		height: 100%;
		background: var(--accent);
	}
	.meter div.near {
		background: var(--warn);
	}
	.meter div.over {
		background: var(--bad);
	}
</style>
