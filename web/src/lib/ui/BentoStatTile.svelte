<script lang="ts">
  import type { IconName } from './iconsax-paths';
  import Icons from './Icons.svelte';

  interface Props {
    label: string;
    value: string | number;
    meta?: string;
    icon?: IconName;
    tone?: 'default' | 'accent' | 'success' | 'warning' | 'danger';
    span?: 'auto' | '3' | '4' | '5' | '6' | '7' | '8';
    featured?: boolean;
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
    featured = false,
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

  const spanClass = $derived(span === 'auto' ? '' : `gx-bento-span-${span}`);
  const surfaceClass = $derived(
    active
      ? 'gx-bento-tile-accent'
      : featured
        ? 'gx-bento-tile-hero'
        : '',
  );
  const iconClass = $derived(
    tone === 'accent' || active ? 'text-accent' : 'text-text-subtle',
  );
</script>

{#if onclick}
  <button
    type="button"
    {onclick}
    class="gx-bento-tile gx-bento-tile-interactive {spanClass} {surfaceClass} min-h-[6.5rem] justify-between"
  >
    <span class="flex w-full items-center justify-between gap-2 text-xs font-medium text-text-muted">
      <span>{label}</span>
      {#if icon}
        <Icons name={icon} size={14} class={iconClass} />
      {/if}
    </span>
    <div class="mt-3">
      <span
        class="block font-medium leading-none tabular-nums tracking-[-0.025em] {featured
          ? 'text-3xl sm:text-[2rem]'
          : 'text-2xl'} {valueColor}"
      >
        {value}
      </span>
      {#if meta}
        <span class="mt-1.5 block text-xs tabular-nums text-text-subtle">{meta}</span>
      {/if}
    </div>
  </button>
{:else}
  <div class="gx-bento-tile {spanClass} {surfaceClass} min-h-[6.5rem] justify-between">
    <div class="flex items-center justify-between gap-2 text-xs font-medium text-text-muted">
      <span>{label}</span>
      {#if icon}
        <Icons name={icon} size={14} class={iconClass} />
      {/if}
    </div>
    <div class="mt-3">
      <p
        class="font-medium leading-none tabular-nums tracking-[-0.025em] {featured
          ? 'text-3xl sm:text-[2rem]'
          : 'text-2xl'} {valueColor}"
      >
        {value}
      </p>
      {#if meta}
        <p class="mt-1.5 text-xs tabular-nums text-text-subtle">{meta}</p>
      {/if}
    </div>
  </div>
{/if}
