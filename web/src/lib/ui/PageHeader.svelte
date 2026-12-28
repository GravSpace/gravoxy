<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    title: string;
    subtitle: string;
    actions?: Snippet;
  }

  let { title, subtitle, actions }: Props = $props();
</script>

<header class="flex flex-wrap items-start justify-between gap-4 lg:flex-nowrap lg:items-end">
  <div class="min-w-0 space-y-1">
    <h1 class="text-[1.375rem] font-medium leading-tight tracking-[-0.025em] text-text sm:text-2xl">{title}</h1>
    <p class="max-w-xl text-[13px] leading-relaxed text-text-muted">{subtitle}</p>
  </div>
  {#if actions}
    <div class="flex shrink-0 flex-wrap items-center gap-2">
      {@render actions()}
    </div>
  {/if}
</header>
