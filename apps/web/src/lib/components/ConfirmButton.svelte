<script lang="ts">
	// A button that asks before doing something that cannot be taken back.
	import type { Snippet } from 'svelte';

	let {
		question,
		confirmLabel,
		onconfirm,
		danger = true,
		disabled = false,
		small = false,
		children
	}: {
		question: string;
		confirmLabel: string;
		onconfirm: () => void;
		danger?: boolean;
		disabled?: boolean;
		small?: boolean;
		children: Snippet;
	} = $props();

	let dialog: HTMLDialogElement | undefined = $state();
	const uid = $props.id();
</script>

<button type="button" class={{ danger, small }} {disabled} onclick={() => dialog?.showModal()}>
	{@render children()}
</button>

<dialog bind:this={dialog} aria-labelledby="{uid}-q">
	<form method="dialog">
		<p id="{uid}-q">{question}</p>
		<div class="row end">
			<button value="cancel">Keep it</button>
			<button
				value="confirm"
				class={danger ? 'danger' : 'primary'}
				onclick={(e) => {
					e.preventDefault();
					dialog?.close();
					onconfirm();
				}}>{confirmLabel}</button
			>
		</div>
	</form>
</dialog>

<style>
	dialog {
		background: var(--surface);
		color: var(--text);
		border: 1px solid var(--border-strong);
		border-radius: var(--radius);
		box-shadow: var(--shadow);
		max-width: min(30rem, calc(100vw - 2rem));
		padding: 1.25rem;
	}
	dialog::backdrop {
		background: rgba(0, 0, 0, 0.55);
	}
	.end {
		justify-content: flex-end;
	}
</style>
