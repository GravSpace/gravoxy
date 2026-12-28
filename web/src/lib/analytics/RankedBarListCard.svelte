<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { IconName } from '../ui/iconsax-paths';
  import Icons from '../ui/Icons.svelte';
  import type { RankedItem } from './types';
  import { formatNumber } from './format';

  interface Props {
    title: string;
    subtitle?: string;
    icon: IconName;
    items: RankedItem[];
    span?: '4' | '5' | '6' | '7' | '8' | '12';
    mono?: boolean;
    emptyText?: string;
    onSelect?: (item: RankedItem) => void;
    tabs?: { id: string; label: string }[];
    activeTab?: string;
    onTabChange?: (id: string) => void;
  }

  let {
    title,
    subtitle,
    icon,
    items,
    span = '6',
    mono = false,
    emptyText,
    onSelect,
    tabs,
    activeTab,
    onTabChange,
  }: Props = $props();

  const maxCount = $derived(Math.max(1, ...items.map((i) => i.count)));
  const spanClass = $derived(`gx-bento-span-${span}`);
</script>

<section class="gx-bento-tile {spanClass}">
  <div class="gx-bento-header border-b border-hairline pb-3">
    <div class="min-w-0">
      <div class="flex items-center gap-2">
        <span class="gx-bento-icon-box gx-bento-icon-box-accent">
          <Icons name={icon} size={14} />
        </span>
        <h2 class="truncate text-sm font-medium text-text">{title}</h2>
      </div>
      {#if subtitle}
        <p class="mt-0.5 text-xs text-text-muted">{subtitle}</p>
      {/if}
    </div>

    {#if tabs && tabs.length > 0 && onTabChange}
      <div class="inline-flex rounded-control border border-hairline bg-surface-inset p-0.5">
        {#each tabs as t (t.id)}
          <button
            type="button"
            onclick={() => onTabChange(t.id)}
            class="cursor-pointer rounded-[6px] px-2.5 py-1 text-xs font-medium transition-colors {activeTab === t.id
              ? 'bg-surface-raised text-text shadow-[var(--token-card-shadow)]'
              : 'text-text-muted hover:text-text'}"
          >
            {t.label}
          </button>
        {/each}
      </div>
    {/if}
  </div>

  {#if items.length === 0}
    <p class="py-6 text-xs text-text-muted">{emptyText ?? t('analytics.rank.empty')}</p>
  {:else}
    <ul class="mt-3 space-y-2">
      {#each items as item (`${item.label}-${item.meta ?? ''}`)}
        {@const pct = Math.max(3, Math.round((item.count / maxCount) * 100))}
        <li>
          {#if onSelect}
            <button
              type="button"
              onclick={() => onSelect(item)}
              class="w-full cursor-pointer rounded-control px-2 py-1.5 text-left transition-colors hover:bg-surface-inset"
            >
              <span class="flex items-center justify-between gap-3 text-xs">
                <span class="min-w-0 truncate text-text {mono ? 'font-mono' : 'font-medium'}" title={item.label}>
                  {item.label}
                  {#if item.meta}
                    <span class="ml-1.5 font-mono text-[11px] font-normal text-text-muted">{item.meta}</span>
                  {/if}
                </span>
                <span class="flex shrink-0 items-center gap-2 font-mono tabular-nums">
                  {#if item.blocked > 0}
                    <span class="text-status-warning" title={t('analytics.rank.blockedTitle')}>{item.blocked} blk</span>
                  {/if}
                  {#if item.errors > 0}
                    <span class="text-status-danger" title="5xx">{item.errors} err</span>
                  {/if}
                  <span class="text-text">{formatNumber(item.count)}</span>
                </span>
              </span>
              <span class="gx-bento-bar-track mt-1.5 block">
                <span class="gx-bento-bar-fill block bg-accent" style="width: {pct}%"></span>
              </span>
            </button>
          {:else}
            <div class="rounded-control px-2 py-1.5">
              <div class="flex items-center justify-between gap-3 text-xs">
                <span class="min-w-0 truncate text-text {mono ? 'font-mono' : 'font-medium'}" title={item.label}>
                  {item.label}
                  {#if item.meta}
                    <span class="ml-1.5 font-mono text-[11px] font-normal text-text-muted">{item.meta}</span>
                  {/if}
                </span>
                <span class="shrink-0 font-mono tabular-nums text-text">{formatNumber(item.count)}</span>
              </div>
              <span class="gx-bento-bar-track mt-1.5 block">
                <span class="gx-bento-bar-fill block bg-accent" style="width: {pct}%"></span>
              </span>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>
