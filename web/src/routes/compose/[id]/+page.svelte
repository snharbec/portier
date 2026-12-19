<script lang="ts">
	import { page } from '$app/state';
	import Composer from '#lib/components/Composer.svelte';
</script>

{#key page.params.id}
	<Composer id={page.params.id!} />
{/key}
