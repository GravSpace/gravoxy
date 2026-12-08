<script lang="ts">
  import { Tabs, TabsList, TabsTab } from '@ui-sdk/svelte/tabs';
  import * as api from '../api';
  import type { AuditEvent, RevisionDetail, RevisionSummary, UserRole } from '../types';
  import ConfirmAlert from '../ui/ConfirmAlert.svelte';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import ModalShell from '../ui/ModalShell.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import SelectField from '../ui/SelectField.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';

  const outcomeOptions = [
    { value: '', label: 'Semua Hasil' },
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
    try {
      await api.rollbackRevision(rollbackId);
      rollbackId = null;
      await load();
      onRevisionChanged();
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
        <span>Muat Ulang</span>
      </button>
    {/snippet}
  </PageHeader>

  <InlineError messages={error ? [error] : []} />

  <Tabs value={tab} onValueChange={(v) => (tab = v as 'audit' | 'revisions')}>
    <TabsList class="inline-flex rounded-control border border-hairline bg-surface-raised p-1">
      <TabsTab
        value="audit"
        class="min-h-11 rounded-control px-4 text-sm font-medium text-text-muted data-[selected]:bg-accent data-[selected]:text-accent-text"
      >
        Event Audit ({events.length})
      </TabsTab>
      <TabsTab
        value="revisions"
        class="min-h-11 rounded-control px-4 text-sm font-medium text-text-muted data-[selected]:bg-accent data-[selected]:text-accent-text"
      >
        Riwayat Revisi ({revisions.length})
      </TabsTab>
    </TabsList>
  </Tabs>

  {#if tab === 'audit'}
    <section class="gx-card overflow-hidden">
      <div class="flex flex-wrap items-center justify-between gap-3 border-b border-hairline px-5 py-4">
        <div class="flex items-center gap-2">
          <Icons name="audit" size={16} class="text-text-muted" />
          <h2 class="text-base font-semibold">Jejak Audit</h2>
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
            <input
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
          <button type="submit" class="gx-btn-primary">Cari</button>
        </form>
      </div>

      {#if loading}
        <p class="p-5 text-sm text-text-muted">Memuat event audit…</p>
      {:else if events.length === 0}
        <p class="p-5 text-sm text-text-muted">Tidak ada event audit yang cocok.</p>
      {:else}
        <div class="overflow-x-auto">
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
                <tr class="transition-colors hover:bg-surface/60">
                  <td class="gx-td font-mono text-xs text-text-muted whitespace-nowrap">{ev.created_at}</td>
                  <td class="gx-td font-medium text-text">{ev.actor}</td>
                  <td class="gx-td font-mono text-xs">{ev.action}</td>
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
    <section class="gx-card overflow-hidden">
      <div class="flex items-center gap-2 border-b border-hairline px-5 py-4">
        <Icons name="layer" size={16} class="text-text-muted" />
        <h2 class="text-base font-semibold">Revisi Konfigurasi</h2>
      </div>
      <div class="overflow-x-auto">
        <table class="w-full border-collapse text-left text-sm">
          <thead>
            <tr>
              <th scope="col" class="gx-th">ID Revisi</th>
              <th scope="col" class="gx-th">Dibuat</th>
              <th scope="col" class="gx-th">Host (Aktif)</th>
              <th scope="col" class="gx-th">Status</th>
              <th scope="col" class="gx-th text-right">Aksi</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-hairline">
            {#each revisions as rev (rev.id)}
              <tr class="transition-colors hover:bg-surface/60">
                <td class="gx-td font-mono text-xs">{rev.id}</td>
                <td class="gx-td font-mono text-xs text-text-muted">{rev.created_at}</td>
                <td class="gx-td tabular-nums">{rev.host_count} ({rev.enabled_count})</td>
                <td class="gx-td">
                  <StatusBadge
                    tone={rev.id === servingRevision ? 'success' : rev.state === 'failed' ? 'danger' : 'neutral'}
                    label={rev.id === servingRevision ? 'Serving' : rev.state}
                  />
                </td>
                <td class="gx-td text-right">
                  <div class="inline-flex gap-2">
                    <button type="button" onclick={() => inspectRevision(rev.id)} class="gx-btn-outline">
                      Detail
                    </button>
                    {#if !readOnly && rev.id !== servingRevision}
                      <button type="button" onclick={() => (rollbackId = rev.id)} class="gx-btn-outline">
                        Rollback
                      </button>
                    {/if}
                  </div>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>
  {/if}
</section>

<ModalShell
  open={detailRev !== null}
  icon="layer"
  title={detailRev ? `Detail Revisi ${detailRev.id}` : 'Detail Revisi'}
  onOpenChange={(next) => {
    if (!next) detailRev = null;
  }}
>
  {#if detailRev}
    <div class="space-y-3 text-sm">
      <p><span class="font-medium">Aktor:</span> {detailRev.actor}</p>
      <p><span class="font-medium">Dibuat:</span> <span class="font-mono text-xs">{detailRev.created_at}</span></p>
      <p><span class="font-medium">Jumlah Host:</span> {detailRev.hosts.length} | <span class="font-medium">Streams:</span> {detailRev.streams.length}</p>
      <ul class="gx-inset max-h-60 space-y-1 overflow-y-auto p-3 font-mono text-xs">
        {#each detailRev.hosts as h (h.hostname)}
          <li>{h.hostname} ({h.host_type}) → {h.upstream || h.redirect?.forward_domain || '404'}</li>
        {/each}
      </ul>
      <div class="gx-dialog-footer">
        <button type="button" onclick={() => (detailRev = null)} class="gx-btn-outline">Tutup</button>
      </div>
    </div>
  {/if}
</ModalShell>

<ConfirmAlert
  open={rollbackId !== null}
  title="Aktifkan Rollback ke Revisi Ini?"
  body={rollbackId ? `Revisi ${rollbackId} akan dijadikan konfigurasi aktif yang melayani trafik.` : ''}
  confirmLabel="Aktifkan Rollback"
  onConfirm={confirmRollback}
  onCancel={() => (rollbackId = null)}
/>
