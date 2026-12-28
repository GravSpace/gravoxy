<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { HostDraft, HostView, StreamView } from '../types';
  import ConfirmAlert from '../ui/ConfirmAlert.svelte';
  import { shortRevId } from '../ui/format';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import { buildStructuredDiff, type DiffItem, type WorkflowState } from './host-diff';
  import { toHostDraft } from './host-utils';

  interface Props {
    reviewOpen: boolean;
    pendingId: string | null;
    pendingHosts: HostDraft[] | null;
    pendingStreams: StreamView[] | null;
    servingRevision: string | null;
    serving: HostView[];
    servingStreams: StreamView[];
    drafts: HostDraft[];
    streamDrafts: StreamView[];
    workflowState: WorkflowState;
    busy: boolean;
    confirmApply: boolean;
    onRequestApply: () => void;
    onDismissReview: () => void;
    onConfirmApply: () => void;
    onCancelApply: () => void;
  }

  let {
    reviewOpen,
    pendingId,
    pendingHosts,
    pendingStreams,
    servingRevision,
    serving,
    servingStreams,
    drafts,
    streamDrafts,
    workflowState,
    busy,
    confirmApply,
    onRequestApply,
    onDismissReview,
    onConfirmApply,
    onCancelApply,
  }: Props = $props();

  const items = $derived(
    buildStructuredDiff(
      serving.map(toHostDraft),
      servingStreams,
      pendingHosts ?? drafts,
      pendingStreams ?? streamDrafts,
    ),
  );
  const addedCount = $derived(items.filter((i) => i.kind === 'added').length);
  const changedCount = $derived(items.filter((i) => i.kind === 'changed').length);
  const removedCount = $derived(items.filter((i) => i.kind === 'removed').length);
  const isStale = $derived(workflowState === 'candidate_stale');

  function itemRail(kind: DiffItem['kind']): string {
    if (kind === 'added') return 'border-l-status-success bg-status-success-bg/60';
    if (kind === 'changed') return 'border-l-status-warning bg-status-warning-bg/60';
    return 'border-l-status-danger bg-status-danger-bg/60';
  }

  function itemBadgeTone(kind: DiffItem['kind']): 'success' | 'warning' | 'danger' {
    if (kind === 'added') return 'success';
    if (kind === 'changed') return 'warning';
    return 'danger';
  }

  function itemBadgeLabel(kind: DiffItem['kind']): string {
    if (kind === 'added') return t('hosts.diff.added');
    if (kind === 'changed') return t('hosts.diff.changed');
    return t('hosts.diff.removed');
  }
</script>

{#if reviewOpen && pendingId}
  <section aria-labelledby="review-heading" class="gx-card overflow-hidden">
    <div class="flex flex-wrap items-center justify-between gap-3 border-b border-hairline px-5 py-4">
      <div class="min-w-0">
        <h2 id="review-heading" class="text-base font-medium text-text">
          {t('hosts.review.title')}
        </h2>
        <p class="mt-0.5 flex flex-wrap items-center gap-1.5 text-xs text-text-muted">
          {#if servingRevision}
            <span class="font-mono text-text-muted" title={servingRevision}>
              <span aria-hidden="true">{shortRevId(servingRevision)}</span>
              <span class="sr-only">{servingRevision}</span>
            </span>
          {:else}
            <span>{t('hosts.review.noRevision')}</span>
          {/if}
          <span aria-hidden="true">→</span>
          <span class="font-mono text-text" title={pendingId}>
            <span aria-hidden="true">{shortRevId(pendingId)}</span>
            <span class="sr-only">{pendingId}</span>
          </span>
          <span aria-hidden="true" class="text-border">·</span>
          <span class="font-mono tabular-nums text-text-subtle">
            {t('hosts.diff.summary', { added: addedCount, changed: changedCount, removed: removedCount })}
          </span>
        </p>
      </div>
      <StatusBadge
        tone={isStale ? 'warning' : 'success'}
        label={t('hosts.review.candidate')}
        detail={pendingId}
      />
    </div>

    <div class="space-y-4 p-5">
      {#if isStale}
        <p class="gx-callout-warning">{t('hosts.diff.staleWarning')}</p>
      {/if}

      {#if items.length === 0}
        <p class="rounded-[8px] border border-hairline bg-surface-inset px-3.5 py-2.5 text-xs text-text-muted">
          {t('hosts.diff.noChanges')}
        </p>
      {:else}
        <ul class="space-y-2">
          {#each items as item (`${item.kind}-${item.isStream}-${item.key}`)}
            <li class="rounded-r-[8px] border border-l-2 border-hairline px-3.5 py-2.5 {itemRail(item.kind)}">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <div class="flex min-w-0 flex-wrap items-center gap-2">
                  <StatusBadge tone={itemBadgeTone(item.kind)} label={itemBadgeLabel(item.kind)} />
                  <span class="font-mono text-xs font-medium break-all text-text {item.kind === 'removed' ? 'line-through opacity-80' : ''}">
                    {item.isStream ? `stream${item.key}` : item.key}
                  </span>
                </div>
                <span class="font-mono text-xs break-all text-text-muted">{item.summary}</span>
              </div>

              {#if item.details.length > 0}
                <div class="mt-1.5 flex flex-wrap gap-1.5">
                  {#each item.details as detail (detail)}
                    <span class="rounded-[5px] border border-hairline bg-surface-raised/80 px-2 py-0.5 font-mono text-[11px] text-text-muted">
                      {detail}
                    </span>
                  {/each}
                </div>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}

      <div class="flex flex-wrap items-center gap-2 border-t border-hairline pt-4">
        <button
          type="button"
          onclick={onRequestApply}
          disabled={busy || isStale}
          class={isStale ? 'gx-btn-outline' : 'gx-btn-primary'}
        >
          {t('hosts.review.apply')}
        </button>
        <button type="button" onclick={onDismissReview} class="gx-btn-outline">
          {t('hosts.review.defer')}
        </button>
      </div>
    </div>
  </section>
{/if}

<ConfirmAlert
  open={confirmApply}
  title={t('hosts.review.confirmTitle')}
  body={t('hosts.review.confirmBody')}
  confirmLabel={t('hosts.review.confirmBtn')}
  onConfirm={onConfirmApply}
  onCancel={onCancelApply}
/>
