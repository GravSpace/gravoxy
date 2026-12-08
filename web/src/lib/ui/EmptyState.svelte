<script lang="ts">
  import type { IconName } from './iconsax-paths';
  import Icons from './Icons.svelte';

  interface Props {
    icon: IconName;
    title: string;
    description: string;
    actionLabel?: string;
    onAction?: () => void;
  }

  let { icon, title, description, actionLabel, onAction }: Props = $props();
</script>

<div class="flex flex-col items-center justify-center px-6 py-12 text-center">
  <span class="inline-flex size-12 items-center justify-center rounded-2xl border border-hairline bg-surface text-text-muted">
    <Icons name={icon} size={22} />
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
