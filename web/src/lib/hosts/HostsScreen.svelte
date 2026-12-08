<script lang="ts">
  import { Tabs, TabsList, TabsTab } from '@ui-sdk/svelte/tabs';
  import * as api from '../api';
  import { RequestError } from '../api';
  import type {
    AccessListView,
    CertificateView,
    HostDraft,
    HostView,
    RevisionDiff,
    StatusBody,
    StreamView,
    UserRole,
  } from '../types';
  import ConfirmAlert from '../ui/ConfirmAlert.svelte';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import HostDraftSection from './HostDraftSection.svelte';
  import HostFormModal from './HostFormModal.svelte';
  import HostServingSection from './HostServingSection.svelte';
  import StreamFormModal from './StreamFormModal.svelte';
  import {
    emptyHostDraft,
    emptyStreamDraft,
    formatRevisionDiff,
    toHostDraft,
  } from './host-utils';

  interface Props {
    status: StatusBody | null;
    role: UserRole;
    onRevisionChanged: () => void;
  }

  let { status, role, onRevisionChanged }: Props = $props();

  let tab = $state<'all' | 'proxy' | 'load_balance' | 'redirect' | 'not_found' | 'streams'>('all');
  let search = $state('');
  let serving = $state<HostView[]>([]);
  let servingStreams = $state<StreamView[]>([]);
  let servingRevision = $state<string | null>(null);
  let certificates = $state<CertificateView[]>([]);
  let accessLists = $state<AccessListView[]>([]);
  let drafts = $state<HostDraft[]>([]);
  let streamDrafts = $state<StreamView[]>([]);
  let loading = $state(true);
  let formError = $state<string | null>(null);
  let correlation = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let busy = $state(false);

  let hostModalOpen = $state(false);
  let editingHostIdx = $state<number | null>(null);
  let streamModalOpen = $state(false);
  let editingStreamIdx = $state<number | null>(null);

  let pendingId = $state<string | null>(null);
  let pendingDiff = $state<RevisionDiff | null>(null);
  let reviewOpen = $state(false);
  let confirmApply = $state(false);

  const readOnly = $derived(
    (status !== null && !status.database.reachable) || role === 'viewer',
  );
  const activeCerts = $derived(certificates.filter((c) => !c.revoked));

  function matchesFilter(item: { hostname: string; host_type: string; load_balance: unknown }): boolean {
    const q = search.trim().toLowerCase();
    if (q && !item.hostname.toLowerCase().includes(q)) return false;
    if (tab === 'all') return true;
    if (tab === 'load_balance') return item.host_type === 'proxy' && Boolean(item.load_balance);
    if (tab === 'proxy') return item.host_type === 'proxy' && !item.load_balance;
    return item.host_type === tab;
  }

  const filteredServing = $derived(serving.filter(matchesFilter));
  const filteredDrafts = $derived(drafts.filter(matchesFilter));
  const dirty = $derived(
    JSON.stringify(drafts) !== JSON.stringify(serving.map(toHostDraft)) ||
      JSON.stringify(streamDrafts) !== JSON.stringify(servingStreams),
  );

  async function load() {
    loading = true;
    try {
      const [hosts, certs, acls] = await Promise.all([
        api.listHosts(),
        api.listCertificates(),
        api.listAccessLists(),
      ]);
      serving = hosts.hosts;
      servingStreams = hosts.streams ?? [];
      servingRevision = hosts.serving_revision;
      certificates = certs.certificates;
      accessLists = acls.access_lists;
      drafts = hosts.hosts.map(toHostDraft);
      streamDrafts = (hosts.streams ?? []).map((s) => ({ ...s }));
    } catch (err) {
      formError = err instanceof RequestError ? err.message : 'Daftar host gagal dimuat.';
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void load();
  });

  async function saveRevision() {
    busy = true;
    formError = null;
    correlation = null;
    notice = null;
    try {
      const created = await api.createRevision({
        base: status?.active_revision ?? null,
        hosts: drafts,
        streams: streamDrafts,
      });
      pendingId = created.id;
      const detail = await api.getRevision(created.id);
      pendingDiff = detail.diff;
      reviewOpen = true;
    } catch (error) {
      if (error instanceof RequestError) {
        formError = error.message;
        correlation = error.correlation || null;
      } else {
        formError = 'Revisi tidak dapat disimpan.';
      }
    } finally {
      busy = false;
    }
  }

  async function applyRevision() {
    if (!pendingId) return;
    busy = true;
    formError = null;
    try {
      await api.activateRevision(pendingId);
      notice = 'Revisi diterapkan dan sedang melayani trafik.';
      pendingId = null;
      pendingDiff = null;
      reviewOpen = false;
      await load();
      onRevisionChanged();
    } catch (error) {
      formError = error instanceof RequestError ? error.message : 'Gagal menerapkan revisi.';
    } finally {
      busy = false;
      confirmApply = false;
    }
  }
</script>

<section class="gx-enter space-y-6">
  <PageHeader
    title="Hosts & Streams"
    subtitle="Proxy, Load Balance, Redirect, 404, dan TCP/UDP Stream. Perubahan aktif setelah revisi diterapkan."
  >
    {#snippet actions()}
      {#if servingRevision}
        <StatusBadge tone="success" label="Melayani" detail={servingRevision} />
      {:else}
        <StatusBadge tone="warning" label="Belum ada yang melayani" />
      {/if}
    {/snippet}
  </PageHeader>

  <div class="flex flex-wrap items-center justify-between gap-3">
    <Tabs bind:value={tab}>
      <TabsList aria-label="Filter tipe host" class="flex flex-wrap gap-1 rounded-control border border-hairline bg-surface-raised p-1">
        {#each [['all', 'Semua'], ['proxy', 'Proxy'], ['load_balance', 'Load Balance'], ['redirect', 'Redirect'], ['not_found', '404'], ['streams', 'Streams']] as const as [id, label] (id)}
          <TabsTab
            value={id}
            class="min-h-11 rounded-control px-3 py-1.5 text-sm font-medium text-text-muted data-selected:bg-accent data-selected:text-accent-text"
          >
            {label}
          </TabsTab>
        {/each}
      </TabsList>
    </Tabs>

    <div class="relative w-full sm:w-64">
      <span class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-text-muted">
        <Icons name="search" size={16} />
      </span>
      <input type="search" aria-label="Cari hostname" placeholder="Cari hostname" bind:value={search} class="gx-input pl-9" />
    </div>
  </div>

  {#if notice}
    <div role="status" class="gx-card border-status-success p-4 text-sm font-medium text-status-success">
      {notice}
    </div>
  {/if}
  <InlineError messages={formError ? [formError] : []} />
  {#if correlation}
    <p class="text-xs text-text-muted">ID korelasi: <span class="font-mono">{correlation}</span></p>
  {/if}

  <HostServingSection {loading} hosts={filteredServing} streams={servingStreams} {tab} />

  <section class="gx-card overflow-hidden">
    <div class="flex flex-wrap items-center justify-between gap-3 border-b border-hairline px-5 py-4">
      <h2 class="text-base font-semibold">
        Draf perubahan
        {#if dirty}
          <span class="ml-1.5 text-xs font-medium text-status-warning">(belum disimpan)</span>
        {/if}
      </h2>
      <div class="flex flex-wrap gap-2">
        {#if tab === 'streams'}
          <button type="button" disabled={readOnly} onclick={() => { editingStreamIdx = null; streamModalOpen = true; }} class="gx-btn-outline">
            <Icons name="plus" size={16} />
            <span>Tambah stream</span>
          </button>
        {:else}
          <button type="button" disabled={readOnly} onclick={() => { editingHostIdx = null; hostModalOpen = true; }} class="gx-btn-outline">
            <Icons name="plus" size={16} />
            <span>Tambah host</span>
          </button>
        {/if}
        <button
          type="button"
          disabled={!dirty || busy}
          onclick={() => {
            drafts = serving.map(toHostDraft);
            streamDrafts = servingStreams.map((s) => ({ ...s }));
            reviewOpen = false;
          }}
          class="gx-btn-outline"
        >
          Buang draf
        </button>
        <button type="button" disabled={!dirty || readOnly || busy} onclick={saveRevision} class="gx-btn-primary">
          {busy ? 'Menyimpan…' : 'Simpan revisi'}
        </button>
      </div>
    </div>

    <HostDraftSection
      {tab}
      drafts={filteredDrafts}
      {streamDrafts}
      {readOnly}
      onEditHost={(i) => {
        const target = filteredDrafts[i];
        if (!target) return;
        editingHostIdx = drafts.indexOf(target);
        hostModalOpen = true;
      }}
      onToggleHost={(i) => {
        const target = filteredDrafts[i];
        if (!target) return;
        const realIdx = drafts.indexOf(target);
        drafts = drafts.map((d, idx) => (idx === realIdx ? { ...d, enabled: !d.enabled } : d));
      }}
      onRemoveHost={(i) => {
        const target = filteredDrafts[i];
        if (!target) return;
        const realIdx = drafts.indexOf(target);
        drafts = drafts.filter((_, idx) => idx !== realIdx);
      }}
      onEditStream={(i) => {
        editingStreamIdx = i;
        streamModalOpen = true;
      }}
      onToggleStream={(i) => {
        streamDrafts = streamDrafts.map((s, idx) => (idx === i ? { ...s, enabled: !s.enabled } : s));
      }}
      onRemoveStream={(i) => {
        streamDrafts = streamDrafts.filter((_, idx) => idx !== i);
      }}
    />
  </section>

  {#if reviewOpen && pendingId}
    <section aria-labelledby="review-heading" class="gx-card space-y-3 p-5">
      <h2 id="review-heading" class="text-base font-semibold">Tinjau selisih sebelum menerapkan</h2>
      <p class="text-sm text-text-muted">
        Revisi <span class="gx-chip-mono">{pendingId}</span> tersimpan, belum melayani trafik.
      </p>
      <pre class="gx-inset overflow-x-auto p-3.5 font-mono text-xs">{formatRevisionDiff(pendingDiff, servingRevision, drafts, streamDrafts).join('\n')}</pre>
      <div class="flex flex-wrap gap-2">
        <button type="button" onclick={() => (confirmApply = true)} disabled={busy} class="gx-btn-primary">
          Terapkan revisi
        </button>
        <button type="button" onclick={() => (reviewOpen = false)} class="gx-btn-outline">
          Tunda dulu
        </button>
      </div>
    </section>
  {/if}
</section>

<HostFormModal
  bind:open={hostModalOpen}
  editing={editingHostIdx !== null}
  initial={editingHostIdx !== null ? (drafts[editingHostIdx] ?? emptyHostDraft(tab)) : emptyHostDraft(tab)}
  certificates={activeCerts}
  {accessLists}
  existingHostnames={drafts.filter((_, i) => i !== editingHostIdx).map((d) => d.hostname)}
  onSave={(next) => {
    drafts = editingHostIdx !== null ? drafts.map((d, i) => (i === editingHostIdx ? next : d)) : [...drafts, next];
  }}
  onClose={() => (hostModalOpen = false)}
/>

<StreamFormModal
  bind:open={streamModalOpen}
  editing={editingStreamIdx !== null}
  initial={editingStreamIdx !== null ? (streamDrafts[editingStreamIdx] ?? emptyStreamDraft()) : emptyStreamDraft()}
  existingPorts={streamDrafts.filter((_, i) => i !== editingStreamIdx).map((s) => s.listen_port)}
  onSave={(next) => {
    streamDrafts = editingStreamIdx !== null ? streamDrafts.map((s, i) => (i === editingStreamIdx ? next : s)) : [...streamDrafts, next];
  }}
  onClose={() => (streamModalOpen = false)}
/>

<ConfirmAlert
  open={confirmApply}
  title="Terapkan revisi sekarang?"
  body="Revisi ini akan menggantikan snapshot rute aktif untuk semua request baru."
  confirmLabel="Terapkan"
  onConfirm={applyRevision}
  onCancel={() => (confirmApply = false)}
/>
