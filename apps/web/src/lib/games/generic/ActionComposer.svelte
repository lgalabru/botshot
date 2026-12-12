<script lang="ts">
	// Sends any action by hand: a type and its fields as JSON. The organizer's fallback for a game
	// whose page has no controls yet, and a quick way to test a game's actions.
	import type { GameAction, Json } from '../../api/types.ts';
	import JsonInspector from '../../components/JsonInspector.svelte';

	let { act, disabled = false, suggestions = [] }: { act: (a: GameAction) => Promise<Json>; disabled?: boolean; suggestions?: string[] } = $props();

	const uid = $props.id();
	let type = $state('');
	let fields = $state('{}');
	let problem = $state<string | null>(null);
	let result = $state<{ value: Json } | null>(null);
	let sending = $state(false);

	async function send(event: SubmitEvent) {
		event.preventDefault();
		problem = null;
		let parsed: unknown;
		try {
			parsed = JSON.parse(fields || '{}');
		} catch {
			problem = 'The fields are not valid JSON.';
			return;
		}
		if (parsed == null || typeof parsed !== 'object' || Array.isArray(parsed)) {
			problem = 'The fields are a JSON object.';
			return;
		}
		sending = true;
		const value = await act({ ...(parsed as Record<string, Json>), type: type.trim() });
		result = { value };
		sending = false;
	}
</script>

<form class="composer" onsubmit={send}>
	<div class="field">
		<label for="{uid}-type">Action type</label>
		<input id="{uid}-type" bind:value={type} list="{uid}-types" placeholder="announce" required autocomplete="off" />
		<datalist id="{uid}-types">{#each suggestions as s (s)}<option value={s}></option>{/each}</datalist>
	</div>
	<div class="field">
		<label for="{uid}-fields">Fields (JSON)</label>
		<textarea id="{uid}-fields" bind:value={fields} rows="2" spellcheck="false" aria-invalid={problem ? 'true' : undefined}></textarea>
		{#if problem}<span class="problem" role="alert">{problem}</span>{/if}
	</div>
	<button type="submit" class="small" disabled={disabled || sending || !type.trim()}>{sending ? 'Sending…' : 'Send action'}</button>
	{#if result}<div class="result"><span class="tiny muted">Answer</span><JsonInspector value={result.value} open /></div>{/if}
</form>

<style>
	.composer {
		display: grid;
		grid-template-columns: minmax(8rem, 12rem) minmax(0, 1fr) auto;
		gap: 0.6rem;
		align-items: end;
	}
	.result {
		grid-column: 1 / -1;
	}
	textarea {
		font-family: var(--mono);
		font-size: 0.82rem;
		min-height: 2.25rem;
	}
	@media (max-width: 700px) {
		.composer {
			grid-template-columns: 1fr;
		}
	}
</style>
