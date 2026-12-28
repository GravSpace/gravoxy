<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { RevisionDetail, RevisionSummary } from '../types';
  import ConfirmAlert from '../ui/ConfirmAlert.svelte';
  import Icons from '../ui/Icons.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import { formatTimestamp } from '../ui/format';
  import RevisionDetailModal from './RevisionDetailModal.svelte';

  interface Props {
    revisions: RevisionSummary[];
    servingRevision: string | null;
    readOnly: boolean;
    detailRev: RevisionDetail | null;
    rollbackId: string | null;
    onInspect: (id: string) => void;
    onCloseDetail: () => void;
    onRequestRollback: (id: string) => void;
    onConfirmRollback: () => void;
    onCancelRollback: () => void;
  }

  let {
    revisions,
    servingRevision,
    readOnly,
    detailRev,
    rollbackId,
    onInspect,
    onCloseDetail,
    onRequestRollback,
    onConfirmRollback,
    onCancelRollback,
  }: Props = $props();
</script>

<section class="gx-card overflow-hidden">
  <div class="flex items-center justify-between gap-3 border-b border-hairline px-5 py-4">
    <div class="flex items-center gap-2">
      <Icons name="layer" size={16} class="text-text-muted" />
      <h2 class="text-base font-medium text-text">{t('rev.title')}</h2>
    </div>
    <span class="gx-chip-mono tabular-nums">{t('rev.count', { count: revisions.length })}</span>
  </div>

  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div role="region" aria-label={t('rev.tableAria')} tabindex="0" class="gx-table-wrap">
    <table class="w-full border-collapse text-left text-sm">
      <thead>
        <tr>
          <th scope="col" class="gx-th">{t('rev.colId')}</th>
          <th scope="col" class="gx-th">{t('rev.colCreated')}</th>
          <th scope="col" class="gx-th">{t('rev.colHosts')}</th>
          <th scope="col" class="gx-th">{t('rev.colStatus')}</th>
          <th scope="col" class="gx-th text-right">{t('rev.colActions')}</th>
        </tr>
      </thead>
      <tbody class="divide-y divide-hairline">
        {#each revisions as rev (rev.id)}
          <tr class="transition-colors hover:bg-surface">
            <td class="gx-td font-mono text-xs text-text">{rev.id}</td>
            <td class="gx-td font-mono text-xs tabular-nums whitespace-nowrap text-text-muted" title={rev.created_at}>
              {formatTimestamp(rev.created_at)}
            </td>
            <td class="gx-td tabular-nums text-text">{rev.host_count} ({rev.enabled_count})</td>
            <td class="gx-td">
              <StatusBadge
                tone={rev.id === servingRevision ? 'success' : rev.state === 'failed' ? 'danger' : 'neutral'}
                label={rev.id === servingRevision ? t('rev.serving') : rev.state}
              />
            </td>
            <td class="gx-td text-right">
              <div class="inline-flex gap-2">
                <button type="button" onclick={() => onInspect(rev.id)} class="gx-btn-outline">
                  {t('rev.detail')}
                </button>
                {#if !readOnly && rev.id !== servingRevision}
                  <button type="button" onclick={() => onRequestRollback(rev.id)} class="gx-btn-outline">
                    {t('rev.rollback')}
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

<RevisionDetailModal {detailRev} onClose={onCloseDetail} />

<ConfirmAlert
  open={rollbackId !== null}
  title={t('rev.rollbackConfirmTitle')}
  body={rollbackId ? t('rev.rollbackConfirmBody', { id: rollbackId }) : ''}
  confirmLabel={t('rev.rollbackConfirmBtn')}
  onConfirm={onConfirmRollback}
  onCancel={onCancelRollback}
/>
