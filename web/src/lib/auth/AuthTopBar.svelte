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
      class="inline-flex size-8 items-center justify-center rounded-control bg-chrome text-sm font-bold text-chrome-text"
    >
      G
    </span>
    <span class="text-base font-semibold tracking-tight">Gravoxy</span>
  </div>

  <div
    role="group"
    aria-label="Pilih tema tampilan"
    class="inline-flex items-center gap-1 rounded-control border border-hairline bg-surface-raised p-1"
  >
    {#each ['system', 'light', 'dark'] as const as pref (pref)}
      <button
        type="button"
        aria-pressed={theme === pref}
        onclick={() => onThemeChange(pref)}
        class="inline-flex min-h-11 items-center gap-1.5 rounded-control px-2.5 text-xs font-medium transition-colors {theme ===
        pref
          ? 'bg-accent text-accent-text'
          : 'text-text-muted hover:text-text'}"
      >
        <Icons name={themeIcon(pref)} size={14} />
        <span>{pref === 'system' ? 'Sistem' : pref === 'light' ? 'Terang' : 'Gelap'}</span>
      </button>
    {/each}
  </div>
</div>
