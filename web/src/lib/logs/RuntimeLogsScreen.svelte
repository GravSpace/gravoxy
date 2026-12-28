<script lang="ts">
  import { Input } from '@ui-sdk/svelte/input';
  import * as api from '../api';
  import type { RuntimeLogEntry } from '../types';
  import BentoStatTile from '../ui/BentoStatTile.svelte';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import SelectField from '../ui/SelectField.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import { formatTimestamp } from '../ui/format';

  const streamOptions = [
    { value: '', label: 'Semua stream' },
    { value: 'proxy', label: 'proxy' },
    { value: 'admin', label: 'admin' },
    { value: 'acme', label: 'acme' },
    { value: 'stream', label: 'stream' },
  ];

  const levelOptions = [
    { value: '', label: 'Semua level' },
    { value: 'info', label: 'info' },
    { value: 'warn', label: 'warn' },
    { value: 'error', label: 'error' },
  ];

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
      error = err instanceof Error ? err.message : 'Gagal memuat Runtime Logs.';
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
    title="Logs Runtime"
    subtitle="Catatan langsung teredaksi dari data plane proxy, kontrol admin, ACME, dan TCP/UDP streams."
  >
    {#snippet actions()}
      <button type="button" onclick={load} class="gx-btn-outline">
        <Icons name="refresh" size={16} />
        <span>Segarkan</span>
      </button>
    {/snippet}
  </PageHeader>

  <InlineError messages={error ? [error] : []} />

  <div class="gx-bento">
    <BentoStatTile label="Stream Proxy" value={proxyCount} meta="HTTP / HTTPS / WS" icon="hosts" active={stream === 'proxy'} onclick={() => { stream = stream === 'proxy' ? '' : 'proxy'; void load(); }} />
    <BentoStatTile label="Stream L4" value={streamCount} meta="TCP / UDP" icon="global" active={stream === 'stream'} onclick={() => { stream = stream === 'stream' ? '' : 'stream'; void load(); }} />
    <BentoStatTile label="ACME & TLS" value={acmeCount} meta="Challenge & renew" icon="shield" active={stream === 'acme'} onclick={() => { stream = stream === 'acme' ? '' : 'acme'; void load(); }} />
    <BentoStatTile label="Warn & Error" value={alertCount} meta="Klik untuk filter warn" icon="terminal" tone={alertCount > 0 ? 'warning' : 'default'} active={level === 'warn'} onclick={() => { level = level === 'warn' ? '' : 'warn'; void load(); }} />
  </div>

  <section class="gx-card overflow-hidden">
    <div class="flex flex-wrap items-center justify-between gap-3 border-b border-hairline px-5 py-4">
      <div class="flex items-center gap-2">
        <Icons name="terminal" size={16} class="text-accent" />
        <h2 class="text-base font-medium text-text">Entri Log Terbaru ({logs.length})</h2>
      </div>
      <form
        onsubmit={(e) => {
          e.preventDefault();
          void load();
        }}
        class="flex flex-wrap items-center gap-2"
      >
        <SelectField
          ariaLabel="Filter stream"
          bind:value={stream}
          options={streamOptions}
          class="w-40"
          onChange={() => void load()}
        />
        <SelectField
          ariaLabel="Filter level"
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
            aria-label="Cari pesan log"
            bind:value={search}
            placeholder="Cari pesan"
            class="gx-input pl-9"
          />
        </div>
        <button type="submit" class="gx-btn-outline">Filter</button>
      </form>
    </div>

    {#if loading}
      <p class="p-5 text-sm text-text-muted">Memuat log runtime…</p>
    {:else if logs.length === 0}
      <p class="p-5 text-sm text-text-muted">Belum ada entri log yang cocok dengan filter saat ini.</p>
    {:else}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div role="region" aria-label="Tabel log runtime" tabindex="0" class="gx-table-wrap">
        <table class="w-full border-collapse text-left text-sm">
          <thead>
            <tr>
              <th scope="col" class="gx-th">Waktu</th>
              <th scope="col" class="gx-th">Stream</th>
              <th scope="col" class="gx-th">Level</th>
              <th scope="col" class="gx-th">Pesan</th>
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
