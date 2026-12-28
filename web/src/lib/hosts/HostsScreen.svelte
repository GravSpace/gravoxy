<script lang="ts">
  import { Input } from '@ui-sdk/svelte/input';
  import { Tabs, TabsList, TabsTab } from '@ui-sdk/svelte/tabs';
  import { toast } from '@ui-sdk/svelte/toast';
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
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import HostDraftSection from './HostDraftSection.svelte';
  import HostDraftToolbar from './HostDraftToolbar.svelte';
  import HostFormModal from './HostFormModal.svelte';
  import HostRevisionReview from './HostRevisionReview.svelte';
  import HostServingSection from './HostServingSection.svelte';
  import HostSummaryBento from './HostSummaryBento.svelte';
  import StreamFormModal from './StreamFormModal.svelte';
  import { emptyHostDraft, emptyStreamDraft, toHostDraft } from './host-utils';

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
  let busy = $state(false);

  let hostModalOpen = $state(false);
  let editingHostIdx = $state<number | null>(null);
  let streamModalOpen = $state(false);
  let editingStreamIdx = $state<number | null>(null);

  let pendingId = $state<string | null>(null);
  let pendingDiff = $state<RevisionDiff | null>(null);
  let reviewOpen = $state(false);
  let confirmApply = $state(false);

  const readOnly = $derived((status !== null && !status.database.reachable) || role === 'viewer');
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
      toast.info('Revisi tersimpan sebagai kandidat', {
        description: `Tinjau selisih ${created.id.slice(0, 10)} sebelum menerapkan.`,
      });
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
      const appliedId = pendingId;
      await api.activateRevision(appliedId);
      pendingId = null;
      pendingDiff = null;
      reviewOpen = false;
      await load();
      onRevisionChanged();
      toast.success('Snapshot aktif diperbarui', {
        description: `Revisi ${appliedId.slice(0, 10)} kini melayani trafik.`,
      });
    } catch (error) {
      formError = error instanceof RequestError ? error.message : 'Gagal menerapkan revisi.';
    } finally {
      busy = false;
      confirmApply = false;
    }
  }

  function mutateHost(filteredIndex: number, updater: (realIdx: number) => void) {
    const target = filteredDrafts[filteredIndex];
    if (!target) return;
    updater(drafts.indexOf(target));
  }
</script>

<section class="gx-enter space-y-6">
  <PageHeader
    title="Hosts & Streams"
    subtitle="Kelola Proxy, Load Balance, Redirect, 404, dan Stream L4. Perubahan aktif setelah revisi diterapkan."
  >
    {#snippet actions()}
      {#if servingRevision}
        <StatusBadge tone="success" label="Melayani" detail={servingRevision} />
      {:else}
        <StatusBadge tone="warning" label="Belum ada yang melayani" />
      {/if}
    {/snippet}
  </PageHeader>

  <HostSummaryBento
    {serving}
    {servingStreams}
    draftCount={drafts.length}
    streamDraftCount={streamDrafts.length}
    {dirty}
    {tab}
    onSelectTab={(next) => (tab = next)}
  />

  <div class="gx-bento-tile flex-row flex-wrap items-center justify-between gap-3 py-3">
    <Tabs bind:value={tab}>
      <TabsList aria-label="Filter tipe host">
        {#each [['all', 'Semua'], ['proxy', 'Proxy'], ['load_balance', 'Load Balance'], ['redirect', 'Redirect'], ['not_found', '404'], ['streams', 'Streams']] as const as [id, label] (id)}
          <TabsTab value={id}>{label}</TabsTab>
        {/each}
      </TabsList>
    </Tabs>

    <div class="relative w-full sm:w-64">
      <span class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-text-muted">
        <Icons name="search" size={16} />
      </span>
      <Input type="search" aria-label="Cari hostname" placeholder="Cari hostname" bind:value={search} class="gx-input pl-9" />
    </div>
  </div>

  <InlineError messages={formError ? [formError] : []} />
  {#if correlation}
    <p class="text-xs text-text-muted">ID korelasi: <span class="font-mono">{correlation}</span></p>
  {/if}

  <HostServingSection {loading} hosts={filteredServing} streams={servingStreams} {tab} />

  <section class="gx-card overflow-hidden">
    <HostDraftToolbar
      {tab}
      {dirty}
      {readOnly}
      {busy}
      onAddHost={() => {
        editingHostIdx = null;
        hostModalOpen = true;
      }}
      onAddStream={() => {
        editingStreamIdx = null;
        streamModalOpen = true;
      }}
      onDiscard={() => {
        drafts = serving.map(toHostDraft);
        streamDrafts = servingStreams.map((s) => ({ ...s }));
        reviewOpen = false;
      }}
      onSave={saveRevision}
    />

    <HostDraftSection
      {tab}
      drafts={filteredDrafts}
      {streamDrafts}
      {readOnly}
      onEditHost={(i) => mutateHost(i, (idx) => { editingHostIdx = idx; hostModalOpen = true; })}
      onToggleHost={(i) => mutateHost(i, (idx) => { drafts = drafts.map((d, k) => (k === idx ? { ...d, enabled: !d.enabled } : d)); })}
      onRemoveHost={(i) => mutateHost(i, (idx) => { drafts = drafts.filter((_, k) => k !== idx); })}
      onEditStream={(i) => { editingStreamIdx = i; streamModalOpen = true; }}
      onToggleStream={(i) => { streamDrafts = streamDrafts.map((s, k) => (k === i ? { ...s, enabled: !s.enabled } : s)); }}
      onRemoveStream={(i) => { streamDrafts = streamDrafts.filter((_, k) => k !== i); }}
    />
  </section>

  <HostRevisionReview
    {reviewOpen}
    {pendingId}
    {pendingDiff}
    {servingRevision}
    {drafts}
    {streamDrafts}
    {busy}
    {confirmApply}
    onRequestApply={() => (confirmApply = true)}
    onDismissReview={() => (reviewOpen = false)}
    onConfirmApply={applyRevision}
    onCancelApply={() => (confirmApply = false)}
  />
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
