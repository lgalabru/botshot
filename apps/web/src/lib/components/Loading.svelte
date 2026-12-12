<script lang="ts">
	let { label = 'Loading…' }: { label?: string } = $props();
</script>

<div class="loading" role="status" aria-live="polite">
	<span class="spinner" aria-hidden="true"></span>
	{label}
</div>

<style>
	.loading {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		color: var(--text-2);
		padding: 1rem 0;
	}
	.spinner {
		width: 1rem;
		height: 1rem;
		border-radius: 50%;
		border: 2px solid var(--border-strong);
		border-top-color: var(--accent);
		animation: spin 0.8s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
</style>
