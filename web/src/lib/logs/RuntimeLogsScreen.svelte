<script lang="ts">
  import { Input } from '@ui-sdk/svelte/input';
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import { t } from '../i18n/index.svelte';
  import type { RuntimeLogEntry } from '../types';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import SelectField from '../ui/SelectField.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import { formatTimestamp } from '../ui/format';

  const streamOptions = $derived([
    { value: '', label: t('logs.allStreams') },
    { value: 'proxy', label: 'proxy' },
    { value: 'admin', label: 'admin' },
    { value: 'acme', label: 'acme' },
    { value: 'stream', label: 'stream' },
  ]);

  const levelOptions = $derived([
    { value: '', label: t('logs.allLevels') },
    { value: 'info', label: 'info' },
    { value: 'warn', label: 'warn' },
    { value: 'error', label: 'error' },
  ]);

  let stream = $state('');
  let level = $state('');
  let search = $state('');
  let logs = $state<RuntimeLogEntry[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);

  async function load() {
    loading = true;
    error = null;
    try {
      const res = await api.listRuntimeLogs({
        stream: stream || undefined,
        level: level || undefined,
        q: search.trim() || undefined,
        limit: 200,
      });
      logs = res.logs;
    } catch (err) {
      const msg = err instanceof Error ? err.message : t('logs.loadError');
      error = msg;
      toast.error(msg);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void load();
  });

  function levelTone(lvl: string): 'danger' | 'warning' | 'neutral' {
    if (lvl === 'error') return 'danger';
    if (lvl === 'warn') return 'warning';
    return 'neutral';
  }

  const proxyCount = $derived(logs.filter((l) => l.stream === 'proxy').length);
  const streamCount = $derived(logs.filter((l) => l.stream === 'stream').length);
  const acmeCount = $derived(logs.filter((l) => l.stream === 'acme').length);
  const alertCount = $derived(logs.filter((l) => l.level === 'warn' || l.level === 'error').length);
</script>

<section class="gx-enter space-y-6">
  <PageHeader
    title={t('logs.title')}
    subtitle={t('logs.subtitle')}
  >
    {#snippet actions()}
      <button type="button" onclick={load} class="gx-btn-outline">
        <Icons name="refresh" size={16} />
        <span>{t('common.refresh')}</span>
      </button>
    {/snippet}
  </PageHeader>

  <InlineError messages={error ? [error] : []} />

  <div class="gx-bento">
    <section class="gx-bento-tile gx-bento-span-8 justify-between gap-4">
      <div class="gx-bento-header">
        <div class="flex items-center gap-2.5">
          <span class="gx-bento-icon-box">
            <Icons name="terminal" size={14} />
          </span>
          <div>
            <h2 class="text-sm font-medium text-text">{t('logs.distTitle')}</h2>
            <p class="text-xs text-text-muted">{t('logs.distSub')}</p>
          </div>
        </div>
        <span class="gx-chip-mono tabular-nums">{t('logs.lineCount', { count: logs.length })}</span>
      </div>
      <div class="grid grid-cols-3 gap-3">
        <button type="button" onclick={() => { stream = stream === 'proxy' ? '' : 'proxy'; void load(); }} class="gx-inset cursor-pointer p-3 text-left transition-colors {stream === 'proxy' ? 'border-accent bg-accent-soft' : 'hover:border-border'}">
          <p class="text-xs text-text-muted">{t('logs.proxyL7')}</p>
          <p class="mt-1.5 text-2xl font-medium leading-none tabular-nums text-text">{proxyCount}</p>
        </button>
        <button type="button" onclick={() => { stream = stream === 'stream' ? '' : 'stream'; void load(); }} class="gx-inset cursor-pointer p-3 text-left transition-colors {stream === 'stream' ? 'border-accent bg-accent-soft' : 'hover:border-border'}">
          <p class="text-xs text-text-muted">{t('logs.streamL4')}</p>
          <p class="mt-1.5 text-2xl font-medium leading-none tabular-nums text-text">{streamCount}</p>
        </button>
        <button type="button" onclick={() => { stream = stream === 'acme' ? '' : 'acme'; void load(); }} class="gx-inset cursor-pointer p-3 text-left transition-colors {stream === 'acme' ? 'border-accent bg-accent-soft' : 'hover:border-border'}">
          <p class="text-xs text-text-muted">{t('logs.acmeTls')}</p>
          <p class="mt-1.5 text-2xl font-medium leading-none tabular-nums text-text">{acmeCount}</p>
        </button>
      </div>
    </section>

    <button type="button" onclick={() => { level = level === 'warn' ? '' : 'warn'; void load(); }} class="gx-bento-tile gx-bento-tile-interactive gx-bento-span-4 justify-between gap-3 {level === 'warn' ? 'gx-bento-tile-accent' : ''}">
      <div class="flex w-full items-center justify-between gap-2">
        <span class="text-sm font-medium text-text">{t('logs.warnError')}</span>
        <span class="gx-bento-icon-box">
          <Icons name="shield" size={14} />
        </span>
      </div>
      <div>
        <p class="text-3xl font-medium leading-none tabular-nums tracking-[-0.025em] {alertCount > 0 ? 'text-status-warning' : 'text-status-success'}">{alertCount}</p>
        <p class="mt-2 text-xs text-text-muted">{t('logs.warnFilterHint')}</p>
      </div>
    </button>
  </div>

  <section class="gx-card overflow-hidden">
    <div class="flex flex-wrap items-center justify-between gap-3 border-b border-hairline px-5 py-4">
      <div class="flex items-center gap-2">
        <Icons name="terminal" size={16} class="text-accent" />
        <h2 class="text-base font-medium text-text">{t('logs.recentTitle', { count: logs.length })}</h2>
      </div>
      <form
        onsubmit={(e) => {
          e.preventDefault();
          void load();
        }}
        class="flex flex-wrap items-center gap-2"
      >
        <SelectField
          ariaLabel={t('logs.filterStreamAria')}
          bind:value={stream}
          options={streamOptions}
          class="w-40"
          onChange={() => void load()}
        />
        <SelectField
          ariaLabel={t('logs.filterLevelAria')}
          bind:value={level}
          options={levelOptions}
          class="w-36"
          onChange={() => void load()}
        />
        <div class="relative">
          <span class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-text-muted">
            <Icons name="search" size={15} />
          </span>
          <Input
            type="search"
            aria-label={t('logs.searchAria')}
            bind:value={search}
            placeholder={t('logs.searchPlaceholder')}
            class="gx-input pl-9"
          />
        </div>
        <button type="submit" class="gx-btn-outline">{t('logs.filterBtn')}</button>
      </form>
    </div>

    {#if loading}
      <p class="p-5 text-sm text-text-muted">{t('logs.loading')}</p>
    {:else if logs.length === 0}
      <p class="p-5 text-sm text-text-muted">{t('logs.empty')}</p>
    {:else}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div role="region" aria-label={t('logs.tableAria')} tabindex="0" class="gx-table-wrap">
        <table class="w-full border-collapse text-left text-sm">
          <thead>
            <tr>
              <th scope="col" class="gx-th">{t('logs.colTime')}</th>
              <th scope="col" class="gx-th">{t('logs.colStream')}</th>
              <th scope="col" class="gx-th">{t('logs.colLevel')}</th>
              <th scope="col" class="gx-th">{t('logs.colMessage')}</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-hairline font-mono text-xs">
            {#each logs as entry, idx (`${idx}-${entry.timestamp}`)}
              <tr class="transition-colors hover:bg-surface">
                <td class="gx-td tabular-nums whitespace-nowrap text-text-muted" title={entry.timestamp}>
                  {formatTimestamp(entry.timestamp)}
                </td>
                <td class="gx-td"><span class="gx-chip-mono">{entry.stream}</span></td>
                <td class="gx-td">
                  <StatusBadge tone={levelTone(entry.level)} label={entry.level} />
                </td>
                <td class="gx-td break-all text-text">{entry.message}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>
</section>
