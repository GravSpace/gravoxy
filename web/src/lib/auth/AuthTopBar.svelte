<script lang="ts">
  import {
    SegmentedControl,
    SegmentedControlIndicator,
    SegmentedControlItem,
  } from '@ui-sdk/svelte/segmented-control';
  import { getLocale, isLocale, LOCALE_OPTIONS, setLocale, t } from '../i18n/index.svelte';
  import type { ThemePreference } from '../types';
  import BrandMark from '../ui/BrandMark.svelte';
  import Icons from '../ui/Icons.svelte';

  interface Props {
    version: string | null;
    theme: ThemePreference;
    onThemeChange: (next: ThemePreference) => void;
  }

  let { version, theme, onThemeChange }: Props = $props();

  const options = $derived<readonly { value: ThemePreference; label: string; icon: 'monitor' | 'sun' | 'moon' }[]>([
    { value: 'system', label: t('theme.system'), icon: 'monitor' },
    { value: 'light', label: t('theme.light'), icon: 'sun' },
    { value: 'dark', label: t('theme.dark'), icon: 'moon' },
  ]);
</script>

<div class="col-span-2 flex flex-col gap-3 sm:col-span-12 sm:flex-row sm:items-stretch">
  <div class="gx-bento-tile gx-bento-tile-compact flex-1 flex-row items-center justify-between gap-3">
    <div class="flex min-w-0 items-center gap-3">
      <BrandMark size={34} variant="tile" />
      <div class="min-w-0 leading-tight">
        <p class="truncate text-sm font-semibold tracking-tight text-text">Gravoxy</p>
        <p class="truncate text-xs text-text-muted">{t('auth.controlPlane')}</p>
      </div>
    </div>
    {#if version}
      <span class="shrink-0 rounded-[6px] border border-hairline bg-surface-inset px-2 py-0.5 font-mono text-[11px] tabular-nums text-text-muted">
        v{version}
      </span>
    {/if}
  </div>

  <div class="gx-bento-tile gx-bento-tile-compact shrink-0 flex-row items-center justify-between gap-2 sm:justify-end">
    <div class="gx-auth-seg">
      <SegmentedControl
        aria-label={t('locale.selectLabel')}
        value={getLocale()}
        onValueChange={(next) => {
          if (isLocale(next)) {
            setLocale(next);
          }
        }}
      >
        <SegmentedControlIndicator />
        {#each LOCALE_OPTIONS as opt (opt.value)}
          <SegmentedControlItem value={opt.value}>
            <span class="font-mono text-xs">{opt.short}</span>
          </SegmentedControlItem>
        {/each}
      </SegmentedControl>
    </div>

    <div class="gx-auth-icon-seg">
      <SegmentedControl
        aria-label={t('theme.selectLabel')}
        value={theme}
        onValueChange={(next) => {
          if (next === 'system' || next === 'light' || next === 'dark') {
            onThemeChange(next);
          }
        }}
      >
        <SegmentedControlIndicator />
        {#each options as opt (opt.value)}
          <SegmentedControlItem value={opt.value} aria-label={opt.label} title={opt.label}>
            <Icons name={opt.icon} size={15} />
          </SegmentedControlItem>
        {/each}
      </SegmentedControl>
    </div>
  </div>
</div>
