<script lang="ts">
  import type { IconName } from './iconsax-paths';
  import Icons from './Icons.svelte';

  interface Props {
    icon: IconName;
    title: string;
    description: string;
    compact?: boolean;
    actionLabel?: string;
    onAction?: () => void;
  }

  let { icon, title, description, compact = false, actionLabel, onAction }: Props = $props();
</script>

{#if compact}
  <div class="flex flex-wrap items-center justify-between gap-4 px-5 py-5">
    <div class="flex min-w-0 items-center gap-3">
      <Icons name={icon} size={16} class="shrink-0 text-text-subtle" />
      <div class="min-w-0">
        <p class="text-[13px] font-medium text-text">{title}</p>
        <p class="mt-0.5 text-xs leading-relaxed text-text-muted">{description}</p>
      </div>
    </div>
    {#if actionLabel && onAction}
      <button type="button" onclick={onAction} class="gx-btn-outline shrink-0">
        <Icons name="plus" size={14} />
        <span>{actionLabel}</span>
      </button>
    {/if}
  </div>
{:else}
  <div class="flex flex-col items-center justify-center px-6 py-10 text-center">
    <Icons name={icon} size={20} class="text-text-subtle" />
    <p class="mt-3 text-sm font-medium text-text">{title}</p>
    <p class="mt-1 max-w-sm text-xs leading-relaxed text-text-muted">{description}</p>
    {#if actionLabel && onAction}
      <button type="button" onclick={onAction} class="gx-btn-primary mt-4">
        <Icons name="plus" size={14} />
        <span>{actionLabel}</span>
      </button>
    {/if}
  </div>
{/if}
