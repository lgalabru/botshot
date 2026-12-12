<script lang="ts">
	import type { FeedStatus } from '../feed/client.ts';

	let { status, problem = null }: { status: FeedStatus; problem?: string | null } = $props();

	const LABEL: Record<FeedStatus, string> = {
		connecting: 'Connecting…',
		live: 'Feed live',
		reconnecting: 'Not live: reconnecting',
		stopped: 'Not live'
	};
</script>

<span class={['feed', status]} role="status" title={problem ?? undefined}>
	<span class="mark" aria-hidden="true"></span>
	{LABEL[status]}
</span>

<style>
	.feed {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.8rem;
		font-weight: 600;
		color: var(--text-2);
		white-space: nowrap;
	}
	.mark {
		width: 0.55rem;
		height: 0.55rem;
		border-radius: 50%;
		border: 2px solid currentColor;
	}
	.live {
		color: var(--good);
	}
	.live .mark {
		background: currentColor;
	}
	.reconnecting,
	.stopped {
		color: var(--warn);
	}
	.reconnecting .mark {
		border-style: dashed;
		animation: spin 1.5s linear infinite;
	}
	.stopped .mark {
		border-radius: 1px;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
</style>
