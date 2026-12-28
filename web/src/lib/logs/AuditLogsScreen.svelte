<script lang="ts">
  import { Input } from '@ui-sdk/svelte/input';
  import { Tabs, TabsList, TabsTab } from '@ui-sdk/svelte/tabs';
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import type { AuditEvent, RevisionDetail, RevisionSummary, UserRole } from '../types';
  import BentoStatTile from '../ui/BentoStatTile.svelte';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import SelectField from '../ui/SelectField.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import { formatTimestamp } from '../ui/format';
  import RevisionsSection from './RevisionsSection.svelte';

  const outcomeOptions = [
    { value: '', label: 'Semua hasil' },
    { value: 'ok', label: 'ok' },
    { value: 'denied', label: 'denied' },
    { value: 'error', label: 'error' },
  ];

  interface Props {
    servingRevision: string | null;
    role: UserRole;
    onRevisionChanged: () => void;
  }

  let { servingRevision, role, onRevisionChanged }: Props = $props();

  let tab = $state<'audit' | 'revisions'>('audit');
  let events = $state<AuditEvent[]>([]);
  let revisions = $state<RevisionSummary[]>([]);
  let search = $state('');
  let outcomeFilter = $state('');
  let loading = $state(true);
  let error = $state<string | null>(null);
  let detailRev = $state<RevisionDetail | null>(null);
  let rollbackId = $state<string | null>(null);

  const readOnly = $derived(role === 'viewer');
  const okCount = $derived(events.filter((e) => e.outcome === 'ok' || e.outcome === 'success').length);
  const deniedCount = $derived(events.filter((e) => e.outcome === 'denied').length);
  const errorCount = $derived(events.filter((e) => e.outcome === 'error').length);

  async function load() {
    loading = true;
    error = null;
    try {
      const [aRes, rRes] = await Promise.all([
        api.listAuditEvents({
          limit: 100,
          outcome: outcomeFilter || undefined,
          q: search.trim() || undefined,
        }),
        api.listRevisions(),
      ]);
      events = aRes.events;
      revisions = rRes.revisions;
    } catch (err) {
      error = err instanceof Error ? err.message : 'Gagal memuat Audit Logs.';
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void load();
  });

  async function inspectRevision(id: string) {
    try {
      detailRev = await api.getRevision(id);
    } catch (err) {
      error = err instanceof Error ? err.message : 'Gagal memuat detail revisi.';
    }
  }

  async function confirmRollback() {
    if (!rollbackId) return;
    const target = rollbackId;
    try {
      await api.rollbackRevision(target);
      rollbackId = null;
      await load();
      onRevisionChanged();
      toast.success('Rollback diaktifkan', { description: `Snapshot kembali ke ${target.slice(0, 10)}.` });
    } catch (err) {
      error = err instanceof Error ? err.message : 'Gagal melakukan rollback revisi.';
      rollbackId = null;
    }
  }
</script>

<section class="gx-enter space-y-6">
  <PageHeader
    title="Audit Logs & Revisi"
    subtitle="Pantau perubahan konfigurasi, peristiwa keamanan, dan riwayat aktivasi snapshot."
  >
    {#snippet actions()}
      <button type="button" onclick={load} class="gx-btn-outline">
        <Icons name="refresh" size={16} />
        <span>Muat ulang</span>
      </button>
    {/snippet}
  </PageHeader>

  <InlineError messages={error ? [error] : []} />

  <div class="gx-bento">
    <BentoStatTile label="Event OK" value={okCount} meta="Berhasil tervalidasi" icon="check" tone="success" onclick={() => { outcomeFilter = 'ok'; void load(); }} active={outcomeFilter === 'ok'} />
    <BentoStatTile label="Ditolak" value={deniedCount} meta="Akses denied" icon="lock" tone={deniedCount > 0 ? 'warning' : 'default'} onclick={() => { outcomeFilter = 'denied'; void load(); }} active={outcomeFilter === 'denied'} />
    <BentoStatTile label="Error" value={errorCount} meta="Gagal eksekusi" icon="close" tone={errorCount > 0 ? 'danger' : 'default'} onclick={() => { outcomeFilter = 'error'; void load(); }} active={outcomeFilter === 'error'} />
    <BentoStatTile label="Revisi tersimpan" value={revisions.length} meta={servingRevision ? `Aktif ${servingRevision.slice(0, 8)}` : 'Belum aktif'} icon="layer" tone="accent" onclick={() => (tab = 'revisions')} active={tab === 'revisions'} />
  </div>

  <Tabs value={tab} onValueChange={(v) => (tab = v as 'audit' | 'revisions')}>
    <TabsList>
      <TabsTab value="audit">Event audit ({events.length})</TabsTab>
      <TabsTab value="revisions">Riwayat revisi ({revisions.length})</TabsTab>
    </TabsList>
  </Tabs>

  {#if tab === 'audit'}
    <section class="gx-card overflow-hidden">
      <div class="flex flex-wrap items-center justify-between gap-3 border-b border-hairline px-5 py-4">
        <div class="flex items-center gap-2">
          <Icons name="audit" size={16} class="text-text-muted" />
          <h2 class="text-base font-medium text-text">Jejak Audit</h2>
        </div>
        <form
          onsubmit={(e) => {
            e.preventDefault();
            void load();
          }}
          class="flex flex-wrap items-center gap-2"
        >
          <div class="relative">
            <span class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-text-muted">
              <Icons name="search" size={15} />
            </span>
            <Input
              type="search"
              aria-label="Cari audit log"
              bind:value={search}
              placeholder="Cari aktor atau aksi"
              class="gx-input pl-9"
            />
          </div>
          <SelectField
            ariaLabel="Filter hasil"
            bind:value={outcomeFilter}
            options={outcomeOptions}
            class="w-36"
            onChange={() => void load()}
          />
          <button type="submit" class="gx-btn-outline">Cari</button>
        </form>
      </div>

      {#if loading}
        <p class="p-5 text-sm text-text-muted">Memuat event audit…</p>
      {:else if events.length === 0}
        <p class="p-5 text-sm text-text-muted">Tidak ada event audit yang cocok.</p>
      {:else}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <div role="region" aria-label="Tabel event audit" tabindex="0" class="gx-table-wrap">
          <table class="w-full border-collapse text-left text-sm">
            <thead>
              <tr>
                <th scope="col" class="gx-th">Waktu</th>
                <th scope="col" class="gx-th">Aktor</th>
                <th scope="col" class="gx-th">Aksi</th>
                <th scope="col" class="gx-th">Hasil</th>
                <th scope="col" class="gx-th">Detail</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-hairline">
              {#each events as ev (ev.id)}
                <tr class="transition-colors hover:bg-surface">
                  <td class="gx-td font-mono text-xs tabular-nums whitespace-nowrap text-text-muted" title={ev.created_at}>
                    {formatTimestamp(ev.created_at)}
                  </td>
                  <td class="gx-td font-medium text-text">{ev.actor}</td>
                  <td class="gx-td font-mono text-xs text-text">{ev.action}</td>
                  <td class="gx-td">
                    <StatusBadge
                      tone={ev.outcome === 'ok' || ev.outcome === 'success'
                        ? 'success'
                        : ev.outcome === 'denied'
                          ? 'warning'
                          : 'danger'}
                      label={ev.outcome}
                    />
                  </td>
                  <td class="gx-td text-text-muted">{ev.detail}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>
  {:else}
    <RevisionsSection
      {revisions}
      {servingRevision}
      {readOnly}
      {detailRev}
      {rollbackId}
      onInspect={inspectRevision}
      onCloseDetail={() => (detailRev = null)}
      onRequestRollback={(id) => (rollbackId = id)}
      onConfirmRollback={confirmRollback}
      onCancelRollback={() => (rollbackId = null)}
    />
  {/if}
</section>
