<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    title: string;
    subtitle: string;
    actions?: Snippet;
  }

  let { title, subtitle, actions }: Props = $props();
</script>

<header class="flex flex-wrap items-end justify-between gap-4 border-b border-hairline pb-5">
  <div class="space-y-1">
    <h1 class="text-2xl font-semibold tracking-tight text-text">{title}</h1>
    <p class="text-sm text-text-muted">{subtitle}</p>
  </div>
  {#if actions}
    <div class="flex flex-wrap items-center gap-2">
      {@render actions()}
    </div>
  {/if}
</header>
