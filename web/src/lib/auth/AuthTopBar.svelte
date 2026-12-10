<script lang="ts">
  import type { ThemePreference } from '../types';
  import Icons from '../ui/Icons.svelte';

  interface Props {
    theme: ThemePreference;
    onThemeChange: (next: ThemePreference) => void;
  }

  let { theme, onThemeChange }: Props = $props();

  function themeIcon(pref: ThemePreference): 'monitor' | 'sun' | 'moon' {
    if (pref === 'light') return 'sun';
    if (pref === 'dark') return 'moon';
    return 'monitor';
  }
</script>

<div class="flex flex-wrap items-center justify-between gap-3">
  <div class="flex items-center gap-2.5 lg:invisible">
    <span
      aria-hidden="true"
      class="inline-flex size-8 items-center justify-center rounded-[7px] bg-accent text-xs font-semibold text-accent-text"
    >
      G
    </span>
    <span class="text-base font-semibold tracking-tight">Gravoxy</span>
  </div>

  <div
    role="group"
    aria-label="Pilih tema tampilan"
    class="inline-flex items-center gap-0.5 rounded-control border border-hairline bg-surface-inset p-1"
  >
    {#each ['system', 'light', 'dark'] as const as pref (pref)}
      <button
        type="button"
        aria-pressed={theme === pref}
        onclick={() => onThemeChange(pref)}
        class="inline-flex min-h-8 items-center gap-1.5 rounded-[6px] px-2.5 text-xs font-medium transition-colors {theme ===
        pref
          ? 'border border-hairline bg-surface-raised text-text shadow-[0_1px_2px_rgba(0,0,0,0.08)]'
          : 'border border-transparent text-text-muted hover:text-text'}"
      >
        <Icons name={themeIcon(pref)} size={13} />
        <span>{pref === 'system' ? 'Sistem' : pref === 'light' ? 'Terang' : 'Gelap'}</span>
      </button>
    {/each}
  </div>
</div>
