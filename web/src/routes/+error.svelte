<script lang="ts">
	import { page } from '$app/state';
</script>

<div class="empty">
	{#if page.status === 404}
		<strong>This page does not exist</strong>
		The link may be old, or the mail it pointed to was deleted.
	{:else}
		<strong>Something went wrong</strong>
		{page.error?.message ?? 'The page could not be shown.'}
	{/if}
	<p><a class="btn primary" href="/">Go to Home</a></p>
</div>
