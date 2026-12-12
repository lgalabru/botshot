<script lang="ts">
	import Icon from './Icon.svelte';

	let { text, label = 'Copy', small = true }: { text: string; label?: string; small?: boolean } = $props();
	let copied = $state(false);
	let failed = $state(false);

	async function copy() {
		failed = false;
		try {
			await navigator.clipboard.writeText(text);
			copied = true;
			setTimeout(() => (copied = false), 1600);
		} catch {
			// Clipboard access can be refused (insecure origin, permissions): show the text instead.
			failed = true;
		}
	}
</script>

<button class={{ small }} onclick={copy} type="button">
	<Icon name={copied ? 'check' : 'copy'} size={14} />
	{copied ? 'Copied' : label}
</button>
{#if failed}
	<span class="tiny muted">Copy refused by the browser. Select it: <code>{text}</code></span>
{/if}
