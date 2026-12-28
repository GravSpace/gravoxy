<script lang="ts">
  import type { IconName } from './iconsax-paths';
  import Icons from './Icons.svelte';

  interface Props {
    label: string;
    value: string | number;
    meta?: string;
    icon?: IconName;
    tone?: 'default' | 'accent' | 'success' | 'warning' | 'danger';
    span?: '3' | '4' | '6';
    onclick?: () => void;
    active?: boolean;
  }

  let {
    label,
    value,
    meta,
    icon,
    tone = 'default',
    span = '3',
    onclick,
    active = false,
  }: Props = $props();

  const valueColor = $derived(
    tone === 'accent'
      ? 'text-accent'
      : tone === 'success'
        ? 'text-status-success'
        : tone === 'warning'
          ? 'text-status-warning'
          : tone === 'danger'
            ? 'text-status-danger'
            : 'text-text',
  );

  const spanClass = $derived(`gx-bento-span-${span}`);
</script>

{#if onclick}
  <button
    type="button"
    {onclick}
    class="gx-bento-tile {spanClass} min-h-28 cursor-pointer justify-between text-left hover:border-border hover:bg-surface-inset {active
      ? 'border-accent bg-accent-soft'
      : ''}"
  >
    <span class="flex w-full items-center justify-between gap-2 text-xs font-medium text-text-muted">
      <span>{label}</span>
      {#if icon}
        <Icons name={icon} size={15} class={tone === 'accent' || active ? 'text-accent' : 'text-text-muted'} />
      {/if}
    </span>
    <div class="mt-4">
      <span class="block text-2xl font-medium leading-none tabular-nums tracking-tight sm:text-3xl {valueColor}">
        {value}
      </span>
      {#if meta}
        <span class="mt-2 block text-xs tabular-nums text-text-muted">{meta}</span>
      {/if}
    </div>
  </button>
{:else}
  <div class="gx-bento-tile {spanClass} min-h-28 justify-between">
    <div class="flex items-center justify-between gap-2 text-xs font-medium text-text-muted">
      <span>{label}</span>
      {#if icon}
        <Icons name={icon} size={15} class={tone === 'accent' ? 'text-accent' : 'text-text-muted'} />
      {/if}
    </div>
    <div class="mt-4">
      <p class="text-2xl font-medium leading-none tabular-nums tracking-tight sm:text-3xl {valueColor}">
        {value}
      </p>
      {#if meta}
        <p class="mt-2 text-xs tabular-nums text-text-muted">{meta}</p>
      {/if}
    </div>
  </div>
{/if}
