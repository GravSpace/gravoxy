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
  <div class="flex flex-wrap items-center justify-between gap-4 px-5 py-6">
    <div class="flex min-w-0 items-start gap-3.5">
      <span class="mt-0.5 inline-flex size-9 shrink-0 items-center justify-center rounded-[8px] border border-hairline bg-surface-inset text-text-muted">
        <Icons name={icon} size={16} />
      </span>
      <div class="min-w-0">
        <p class="text-sm font-medium text-text">{title}</p>
        <p class="mt-0.5 text-xs leading-relaxed text-text-muted">{description}</p>
      </div>
    </div>
    {#if actionLabel && onAction}
      <button type="button" onclick={onAction} class="gx-btn-primary shrink-0">
        <Icons name="plus" size={16} />
        <span>{actionLabel}</span>
      </button>
    {/if}
  </div>
{:else}
  <div class="flex flex-col items-center justify-center px-6 py-12 text-center">
    <span class="inline-flex size-11 items-center justify-center rounded-[10px] border border-hairline bg-surface-inset text-text-muted">
      <Icons name={icon} size={18} />
    </span>
    <p class="mt-4 text-sm font-medium text-text">{title}</p>
    <p class="mt-1 max-w-md text-xs leading-relaxed text-text-muted">{description}</p>
    {#if actionLabel && onAction}
      <button type="button" onclick={onAction} class="gx-btn-primary mt-5">
        <Icons name="plus" size={16} />
        <span>{actionLabel}</span>
      </button>
    {/if}
  </div>
{/if}
