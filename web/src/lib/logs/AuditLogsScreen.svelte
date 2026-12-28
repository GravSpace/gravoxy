<script lang="ts">
  import { Input } from '@ui-sdk/svelte/input';
  import { Tabs, TabsList, TabsTab } from '@ui-sdk/svelte/tabs';
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import { t } from '../i18n/index.svelte';
  import type { AuditEvent, RevisionDetail, RevisionSummary, UserRole } from '../types';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import SelectField from '../ui/SelectField.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import { formatTimestamp } from '../ui/format';
  import RevisionsSection from './RevisionsSection.svelte';

  const outcomeOptions = $derived([
    { value: '', label: t('audit.allOutcomes') },
    { value: 'ok', label: 'ok' },
    { value: 'denied', label: 'denied' },
    { value: 'error', label: 'error' },
  ]);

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
      const msg = err instanceof Error ? err.message : t('audit.loadError');
      error = msg;
      toast.error(msg);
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
      toast.error(err instanceof Error ? err.message : t('audit.detailError'));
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
      toast.success(t('audit.rollbackToast'), { description: t('audit.rollbackToastDesc', { id: target.slice(0, 10) }) });
    } catch (err) {
      toast.error(err instanceof Error ? err.message : t('audit.rollbackError'));
      rollbackId = null;
    }
  }
</script>

<section class="gx-enter space-y-6">
  <PageHeader
    title={t('audit.title')}
    subtitle={t('audit.subtitle')}
  >
    {#snippet actions()}
      <button type="button" onclick={load} class="gx-btn-outline">
        <Icons name="refresh" size={16} />
        <span>{t('audit.reload')}</span>
      </button>
    {/snippet}
  </PageHeader>

  <InlineError messages={error ? [error] : []} />

  <div class="gx-bento">
    <section class="gx-bento-tile gx-bento-span-8 justify-between gap-4">
      <div class="gx-bento-header">
        <div class="flex items-center gap-2.5">
          <span class="gx-bento-icon-box">
            <Icons name="audit" size={14} />
          </span>
          <div>
            <h2 class="text-sm font-medium text-text">{t('audit.summaryTitle')}</h2>
            <p class="text-xs text-text-muted">{t('audit.summarySub')}</p>
          </div>
        </div>
        {#if outcomeFilter}
          <button type="button" onclick={() => { outcomeFilter = ''; void load(); }} class="gx-bento-filter-chip">
            {t('audit.filterChip', { value: outcomeFilter })}
          </button>
        {/if}
      </div>
      <div class="grid grid-cols-3 gap-3">
        <button type="button" onclick={() => { outcomeFilter = outcomeFilter === 'ok' ? '' : 'ok'; void load(); }} class="gx-inset cursor-pointer p-3 text-left transition-colors {outcomeFilter === 'ok' ? 'border-accent bg-accent-soft' : 'hover:border-border'}">
          <p class="text-xs text-text-muted">{t('audit.okCount')}</p>
          <p class="mt-1.5 text-2xl font-medium leading-none tabular-nums text-status-success">{okCount}</p>
        </button>
        <button type="button" onclick={() => { outcomeFilter = outcomeFilter === 'denied' ? '' : 'denied'; void load(); }} class="gx-inset cursor-pointer p-3 text-left transition-colors {outcomeFilter === 'denied' ? 'border-accent bg-accent-soft' : 'hover:border-border'}">
          <p class="text-xs text-text-muted">{t('audit.deniedCount')}</p>
          <p class="mt-1.5 text-2xl font-medium leading-none tabular-nums {deniedCount > 0 ? 'text-status-warning' : 'text-text'}">{deniedCount}</p>
        </button>
        <button type="button" onclick={() => { outcomeFilter = outcomeFilter === 'error' ? '' : 'error'; void load(); }} class="gx-inset cursor-pointer p-3 text-left transition-colors {outcomeFilter === 'error' ? 'border-accent bg-accent-soft' : 'hover:border-border'}">
          <p class="text-xs text-text-muted">{t('audit.errorCount')}</p>
          <p class="mt-1.5 text-2xl font-medium leading-none tabular-nums {errorCount > 0 ? 'text-status-danger' : 'text-text'}">{errorCount}</p>
        </button>
      </div>
    </section>

    <button type="button" onclick={() => (tab = 'revisions')} class="gx-bento-tile gx-bento-tile-hero gx-bento-tile-interactive gx-bento-span-4 justify-between gap-3 {tab === 'revisions' ? 'gx-bento-tile-accent' : ''}">
      <div class="flex w-full items-center justify-between gap-2">
        <span class="text-sm font-medium text-text">{t('audit.revisionsCard')}</span>
        <span class="gx-bento-icon-box gx-bento-icon-box-accent">
          <Icons name="layer" size={14} />
        </span>
      </div>
      <div>
        <p class="text-3xl font-medium leading-none tabular-nums tracking-[-0.025em] text-accent">{revisions.length}</p>
        <p class="mt-2 font-mono text-xs text-text-muted">{servingRevision ? t('audit.activeRev', { id: servingRevision.slice(0, 10) }) : t('audit.noActiveSnapshot')}</p>
      </div>
    </button>
  </div>

  <Tabs value={tab} onValueChange={(v) => (tab = v as 'audit' | 'revisions')}>
    <TabsList>
      <TabsTab value="audit">{t('audit.tabAudit', { count: events.length })}</TabsTab>
      <TabsTab value="revisions">{t('audit.tabRevisions', { count: revisions.length })}</TabsTab>
    </TabsList>
  </Tabs>

  {#if tab === 'audit'}
    <section class="gx-card overflow-hidden">
      <div class="flex flex-wrap items-center justify-between gap-3 border-b border-hairline px-5 py-4">
        <div class="flex items-center gap-2">
          <Icons name="audit" size={16} class="text-text-muted" />
          <h2 class="text-base font-medium text-text">{t('audit.trailTitle')}</h2>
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
              aria-label={t('audit.searchAria')}
              bind:value={search}
              placeholder={t('audit.searchPlaceholder')}
              class="gx-input pl-9"
            />
          </div>
          <SelectField
            ariaLabel={t('audit.filterOutcomeAria')}
            bind:value={outcomeFilter}
            options={outcomeOptions}
            class="w-36"
            onChange={() => void load()}
          />
          <button type="submit" class="gx-btn-outline">{t('audit.searchBtn')}</button>
        </form>
      </div>

      {#if loading}
        <p class="p-5 text-sm text-text-muted">{t('audit.loading')}</p>
      {:else if events.length === 0}
        <p class="p-5 text-sm text-text-muted">{t('audit.empty')}</p>
      {:else}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <div role="region" aria-label={t('audit.tableAria')} tabindex="0" class="gx-table-wrap">
          <table class="w-full border-collapse text-left text-sm">
            <thead>
              <tr>
                <th scope="col" class="gx-th">{t('audit.colTime')}</th>
                <th scope="col" class="gx-th">{t('audit.colActor')}</th>
                <th scope="col" class="gx-th">{t('audit.colAction')}</th>
                <th scope="col" class="gx-th">{t('audit.colOutcome')}</th>
                <th scope="col" class="gx-th">{t('audit.colDetail')}</th>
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
