<script lang="ts">
  import {
    SegmentedControl,
    SegmentedControlIndicator,
    SegmentedControlItem,
  } from '@ui-sdk/svelte/segmented-control';
  import type { ThemePreference } from '../types';
  import Icons from '../ui/Icons.svelte';

  interface Props {
    theme: ThemePreference;
    onThemeChange: (next: ThemePreference) => void;
  }

  let { theme, onThemeChange }: Props = $props();

  const options: readonly { value: ThemePreference; label: string; icon: 'monitor' | 'sun' | 'moon' }[] = [
    { value: 'system', label: 'Sistem', icon: 'monitor' },
    { value: 'light', label: 'Terang', icon: 'sun' },
    { value: 'dark', label: 'Gelap', icon: 'moon' },
  ];
</script>

<div class="flex flex-wrap items-center justify-between gap-3">
  <div class="flex items-center gap-2.5 lg:invisible">
    <span
      aria-hidden="true"
      class="inline-flex size-8 items-center justify-center rounded-[8px] bg-cta text-xs font-semibold text-cta-text"
    >
      G
    </span>
    <span class="text-base font-semibold tracking-tight text-text">Gravoxy</span>
  </div>

  <SegmentedControl
    aria-label="Pilih tema tampilan"
    value={theme}
    onValueChange={(next) => {
      if (next === 'system' || next === 'light' || next === 'dark') {
        onThemeChange(next);
      }
    }}
  >
    <SegmentedControlIndicator />
    {#each options as opt (opt.value)}
      <SegmentedControlItem value={opt.value}>
        <Icons name={opt.icon} size={14} />
        <span>{opt.label}</span>
      </SegmentedControlItem>
    {/each}
  </SegmentedControl>
</div>
