<script lang="ts">
  import { Input } from '@ui-sdk/svelte/input';
  import { Tabs, TabsList, TabsTab } from '@ui-sdk/svelte/tabs';
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import { RequestError } from '../api';
  import { t } from '../i18n/index.svelte';
  import type {
    AccessListView,
    CertificateView,
    EnvPolicySummary,
    HostDraft,
    HostView,
    StatusBody,
    StreamView,
    UserRole,
  } from '../types';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import {
    computeHostChanges,
    computeStreamChanges,
    sameDraftState,
    type WorkflowState,
  } from './host-diff';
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

  type HostTab = 'all' | 'proxy' | 'load_balance' | 'redirect' | 'not_found' | 'streams';

  let { status, role, onRevisionChanged }: Props = $props();

  let tab = $state<HostTab>('all');
  let panelView = $state<'draft' | 'serving'>('draft');
  let search = $state('');
  let serving = $state<HostView[]>([]);
  let servingStreams = $state<StreamView[]>([]);
  let servingRevision = $state<string | null>(null);
  let certificates = $state<CertificateView[]>([]);
  let accessLists = $state<AccessListView[]>([]);
  let envPolicy = $state<EnvPolicySummary | null>(null);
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
  let pendingHosts = $state<HostDraft[] | null>(null);
  let pendingStreams = $state<StreamView[] | null>(null);
  let reviewOpen = $state(false);
  let confirmApply = $state(false);

  const readOnly = $derived((status !== null && !status.database.reachable) || role === 'viewer');
  const activeCerts = $derived(certificates.filter((c) => !c.revoked));

  function matchesHost(item: { hostname: string; host_type: string; load_balance: unknown }, kind: HostTab): boolean {
    const q = search.trim().toLowerCase();
    if (q && !item.hostname.toLowerCase().includes(q)) return false;
    if (kind === 'all') return true;
    if (kind === 'load_balance') return item.host_type === 'proxy' && Boolean(item.load_balance);
    if (kind === 'proxy') return item.host_type === 'proxy' && !item.load_balance;
    return item.host_type === kind;
  }

  function matchesStream(s: StreamView): boolean {
    const q = search.trim().toLowerCase();
    if (!q) return true;
    return `${s.listen_port}`.includes(q) || s.upstream_host.toLowerCase().includes(q);
  }

  const filteredServing = $derived(serving.filter((h) => matchesHost(h, tab)));
  const filteredDrafts = $derived(drafts.filter((h) => matchesHost(h, tab)));
  const filteredServingStreams = $derived(servingStreams.filter(matchesStream));
  const filteredDraftStreams = $derived(streamDrafts.filter(matchesStream));

  const hostChanges = $derived(computeHostChanges(serving, drafts));
  const streamChanges = $derived(computeStreamChanges(servingStreams, streamDrafts));
  const filteredRemovedHosts = $derived(hostChanges.removedHosts.filter((h) => matchesHost(h, tab)));
  const filteredRemovedStreams = $derived(streamChanges.removedStreams.filter(matchesStream));

  const dirty = $derived(!sameDraftState(drafts, streamDrafts, serving.map(toHostDraft), servingStreams));
  const workflowState = $derived<WorkflowState>(
    !dirty
      ? 'synced'
      : pendingId && pendingHosts && pendingStreams
        ? sameDraftState(drafts, streamDrafts, pendingHosts, pendingStreams)
          ? 'candidate_ready'
          : 'candidate_stale'
        : 'draft_dirty',
  );

  function tabCount(id: HostTab): number {
    if (id === 'streams') return streamDrafts.length;
    return drafts.filter((h) => matchesHost(h, id)).length;
  }

  function clearCandidate() {
    pendingId = null;
    pendingHosts = null;
    pendingStreams = null;
    reviewOpen = false;
  }

  async function load() {
    loading = true;
    try {
      const [hosts, certs, acls, settingsRes] = await Promise.all([
        api.listHosts(),
        api.listCertificates(),
        api.listAccessLists(),
        role === 'viewer' ? Promise.resolve(null) : api.getSettings().catch(() => null),
      ]);
      serving = hosts.hosts;
      servingStreams = hosts.streams ?? [];
      servingRevision = hosts.serving_revision;
      certificates = certs.certificates;
      accessLists = acls.access_lists;
      envPolicy = settingsRes?.env_policy ?? null;
      drafts = hosts.hosts.map(toHostDraft);
      streamDrafts = (hosts.streams ?? []).map((s) => ({ ...s }));
    } catch (err) {
      const msg = err instanceof RequestError ? err.message : t('hosts.loadError');
      formError = msg;
      toast.error(msg);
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
      const detail = await api.getRevision(created.id);
      pendingId = created.id;
      pendingHosts = detail.hosts;
      pendingStreams = detail.streams;
      reviewOpen = true;
      toast.info(t('hosts.candidateSavedTitle'), {
        description: t('hosts.candidateSavedDesc', { id: created.id.slice(0, 10) }),
      });
    } catch (error) {
      if (error instanceof RequestError) {
        formError = error.message;
        correlation = error.correlation || null;
        toast.error(error.message, {
          description: error.correlation ? t('app.correlationId', { id: error.correlation }) : undefined,
        });
      } else {
        formError = t('hosts.saveError');
        toast.error(formError);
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
      clearCandidate();
      await load();
      onRevisionChanged();
      toast.success(t('hosts.appliedTitle'), {
        description: t('hosts.appliedDesc', { id: appliedId.slice(0, 10) }),
      });
    } catch (error) {
      const msg = error instanceof RequestError ? error.message : t('hosts.applyError');
      formError = msg;
      toast.error(msg);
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

  function mutateStream(filteredIndex: number, updater: (realIdx: number) => void) {
    const target = filteredDraftStreams[filteredIndex];
    if (!target) return;
    updater(streamDrafts.indexOf(target));
  }
</script>

<section class="gx-enter space-y-5">
  <PageHeader title={t('hosts.title')} subtitle={t('hosts.subtitle')}>
    {#snippet actions()}
      {#if servingRevision}
        <StatusBadge tone="success" label={t('hosts.serving')} detail={servingRevision} />
      {:else}
        <StatusBadge tone="warning" label={t('hosts.noneServing')} />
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

  <div class="flex flex-wrap items-center justify-between gap-3 pt-1">
    <Tabs bind:value={tab}>
      <TabsList aria-label={t('hosts.tabAria')}>
        {#each [['all', t('hosts.tab.all')], ['proxy', t('hosts.tab.proxy')], ['load_balance', t('hosts.tab.loadBalance')], ['redirect', t('hosts.tab.redirect')], ['not_found', t('hosts.tab.notFound')], ['streams', t('hosts.tab.streams')]] as const as [id, label] (id)}
          {@const count = tabCount(id)}
          <TabsTab value={id}>
            <span>{label}</span>
            {#if count > 0}
              <span class="ml-1.5 font-mono text-[11px] tabular-nums text-text-subtle">{count}</span>
            {/if}
          </TabsTab>
        {/each}
      </TabsList>
    </Tabs>

    <div class="relative w-full sm:w-72">
      <span class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-text-subtle">
        <Icons name="search" size={14} />
      </span>
      <Input type="search" aria-label={t('hosts.searchPlaceholder')} placeholder={t('hosts.searchPlaceholder')} bind:value={search} class="gx-input pl-8" />
    </div>
  </div>

  <InlineError messages={formError ? [formError] : []} />
  {#if correlation}
    <p class="text-xs text-text-muted">{t('app.correlationId', { id: correlation })}</p>
  {/if}

  <section class="gx-card overflow-hidden">
    <HostDraftToolbar
      {panelView}
      onPanelViewChange={(next) => (panelView = next)}
      {tab}
      draftCount={tab === 'streams' ? filteredDraftStreams.length : filteredDrafts.length}
      servingCount={tab === 'streams' ? filteredServingStreams.length : filteredServing.length}
      {workflowState}
      {dirty}
      {readOnly}
      {busy}
      onAddHost={() => { panelView = 'draft'; editingHostIdx = null; hostModalOpen = true; }}
      onAddStream={() => { panelView = 'draft'; editingStreamIdx = null; streamModalOpen = true; }}
      onDiscard={() => {
        drafts = serving.map(toHostDraft);
        streamDrafts = servingStreams.map((s) => ({ ...s }));
        clearCandidate();
      }}
      onSave={saveRevision}
    />

    {#if panelView === 'serving'}
      <HostServingSection {loading} hosts={filteredServing} streams={filteredServingStreams} {tab} />
    {:else}
      <HostDraftSection
        {tab}
        drafts={filteredDrafts}
        removedHosts={filteredRemovedHosts}
        statusByHost={hostChanges.statusByHost}
        streamDrafts={filteredDraftStreams}
        removedStreams={filteredRemovedStreams}
        statusByPort={streamChanges.statusByPort}
        {readOnly}
        onEditHost={(i) => mutateHost(i, (idx) => { editingHostIdx = idx; hostModalOpen = true; })}
        onCloneHost={(i) => mutateHost(i, (idx) => {
          const src = drafts[idx];
          if (!src) return;
          drafts = [...drafts, { ...src, hostname: `copy-${src.hostname}`, enabled: false }];
          editingHostIdx = drafts.length - 1;
          hostModalOpen = true;
        })}
        onToggleHost={(i) => mutateHost(i, (idx) => { drafts = drafts.map((d, k) => (k === idx ? { ...d, enabled: !d.enabled } : d)); })}
        onRemoveHost={(i) => mutateHost(i, (idx) => { drafts = drafts.filter((_, k) => k !== idx); })}
        onRestoreHost={(h) => { drafts = [...drafts, toHostDraft(h)]; }}
        onEditStream={(i) => mutateStream(i, (idx) => { editingStreamIdx = idx; streamModalOpen = true; })}
        onToggleStream={(i) => mutateStream(i, (idx) => { streamDrafts = streamDrafts.map((s, k) => (k === idx ? { ...s, enabled: !s.enabled } : s)); })}
        onRemoveStream={(i) => mutateStream(i, (idx) => { streamDrafts = streamDrafts.filter((_, k) => k !== idx); })}
        onRestoreStream={(s) => { streamDrafts = [...streamDrafts, { ...s }]; }}
      />
    {/if}
  </section>

  <HostRevisionReview
    {reviewOpen}
    {pendingId}
    {pendingHosts}
    {pendingStreams}
    {servingRevision}
    {serving}
    {servingStreams}
    {drafts}
    {streamDrafts}
    {workflowState}
    {busy}
    {confirmApply}
    onRequestApply={() => (confirmApply = true)}
    onDismissReview={clearCandidate}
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
  {envPolicy}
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
