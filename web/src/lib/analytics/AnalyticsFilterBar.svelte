<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import Icons from '../ui/Icons.svelte';
  import type { AnalyticsFilterState } from './types';

  interface Props {
    chips: [keyof AnalyticsFilterState, string][];
    onRemove: (key: keyof AnalyticsFilterState) => void;
    onClearAll: () => void;
  }

  let { chips, onRemove, onClearAll }: Props = $props();
</script>

{#if chips.length > 0}
  <div class="flex flex-wrap items-center gap-2 text-xs">
    <span class="text-text-muted">{t('analytics.activeFilters')}</span>
    {#each chips as [key, val] (key)}
      <button type="button" onclick={() => onRemove(key)} class="gx-bento-filter-chip">
        <span>{key}: {val}</span>
        <Icons name="x" size={12} />
      </button>
    {/each}
    <button
      type="button"
      onclick={onClearAll}
      class="cursor-pointer px-2 py-1 text-text-muted transition-colors hover:text-text"
    >
      {t('analytics.clearAll')}
    </button>
  </div>
{/if}
