<script lang="ts">
	import type { HouseTraderInfo } from '../api/types.ts';
	import { describeFailure } from '../api/client.ts';
	import { bytes } from '../format.ts';
	import Icon from '../components/Icon.svelte';

	let {
		maxBytes,
		houseTraders = [],
		currentHouse = null,
		onupload,
		onhouse
	}: {
		maxBytes: number;
		houseTraders?: HouseTraderInfo[];
		currentHouse?: string | null;
		onupload: (file: File) => Promise<void>;
		onhouse: (houseId: string) => Promise<void>;
	} = $props();

	let file = $state<File | null>(null);
	let busy = $state(false);
	let error = $state<string | null>(null);
	// svelte-ignore state_referenced_locally
	let house = $state(currentHouse ?? houseTraders[0]?.id ?? '');
	const uid = $props.id();

	const tooBig = $derived(file != null && file.size > maxBytes);

	async function run(task: () => Promise<void>) {
		busy = true;
		error = null;
		try {
			await task();
		} catch (e) {
			error = describeFailure(e);
		} finally {
			busy = false;
		}
	}
</script>

<div class="upload stack">
	<form
		class="field"
		onsubmit={(e) => {
			e.preventDefault();
			if (file && !tooBig) run(() => onupload(file!));
		}}
	>
		<label for="{uid}-file">Trader model (.onnx)</label>
		<input
			id="{uid}-file"
			type="file"
			accept=".onnx,application/octet-stream"
			aria-describedby="{uid}-limit"
			onchange={(e) => (file = (e.currentTarget as HTMLInputElement).files?.[0] ?? null)}
		/>
		<span id="{uid}-limit" class="help">One ONNX file, no external data, at most {bytes(maxBytes)}.</span>
		{#if tooBig}<span class="problem">This file is {bytes(file!.size)}, over the {bytes(maxBytes)} limit.</span>{/if}
		<div><button class="primary" type="submit" disabled={!file || tooBig || busy}><Icon name="upload" /> {busy ? 'Uploading…' : 'Upload model'}</button></div>
	</form>

	{#if houseTraders.length}
		<form
			class="field"
			onsubmit={(e) => {
				e.preventDefault();
				if (house) run(() => onhouse(house));
			}}
		>
			<fieldset>
				<legend>Or play a built-in trader, if the organizer allows it</legend>
				{#each houseTraders as trader (trader.id)}
					<label class="choice">
						<input type="radio" name="{uid}-house" value={trader.id} bind:group={house} />
						<span><strong>{trader.label}</strong> <span class="muted small">{trader.description}</span></span>
					</label>
				{/each}
			</fieldset>
			<div><button type="submit" disabled={!house || busy}>Use this trader</button></div>
		</form>
	{/if}

	{#if error}<div class="notice bad small" role="alert">{error}</div>{/if}
</div>

<style>
	fieldset {
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		padding: 0.5rem 0.75rem;
		margin: 0;
		display: grid;
		gap: 0.3rem;
	}
	legend {
		font-weight: 550;
		font-size: 0.9rem;
		padding: 0 0.3rem;
	}
	.choice {
		display: flex;
		gap: 0.5rem;
		align-items: baseline;
		font-weight: 400;
	}
	input[type='file'] {
		font: inherit;
		font-size: 0.9rem;
	}
</style>
