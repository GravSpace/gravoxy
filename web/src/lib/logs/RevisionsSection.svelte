<script lang="ts">
  import type { RevisionDetail, RevisionSummary } from '../types';
  import ConfirmAlert from '../ui/ConfirmAlert.svelte';
  import Icons from '../ui/Icons.svelte';
  import ModalShell from '../ui/ModalShell.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import { formatTimestamp } from '../ui/format';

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
      <h2 class="text-base font-medium text-text">Revisi Konfigurasi</h2>
    </div>
    <span class="gx-chip-mono tabular-nums">{revisions.length} revisi</span>
  </div>

  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div role="region" aria-label="Tabel riwayat revisi" tabindex="0" class="gx-table-wrap">
    <table class="w-full border-collapse text-left text-sm">
      <thead>
        <tr>
          <th scope="col" class="gx-th">ID revisi</th>
          <th scope="col" class="gx-th">Dibuat</th>
          <th scope="col" class="gx-th">Host (aktif)</th>
          <th scope="col" class="gx-th">Status</th>
          <th scope="col" class="gx-th text-right">Aksi</th>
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
                label={rev.id === servingRevision ? 'Serving' : rev.state}
              />
            </td>
            <td class="gx-td text-right">
              <div class="inline-flex gap-2">
                <button type="button" onclick={() => onInspect(rev.id)} class="gx-btn-outline">
                  Detail
                </button>
                {#if !readOnly && rev.id !== servingRevision}
                  <button type="button" onclick={() => onRequestRollback(rev.id)} class="gx-btn-outline">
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

<ModalShell
  open={detailRev !== null}
  icon="layer"
  title={detailRev ? `Detail Revisi ${detailRev.id}` : 'Detail Revisi'}
  onOpenChange={(next) => {
    if (!next) onCloseDetail();
  }}
>
  {#if detailRev}
    <div class="space-y-3 text-sm">
      <div class="gx-inset grid grid-cols-2 gap-3 p-3.5 text-xs">
        <div>
          <p class="text-text-muted">Aktor</p>
          <p class="mt-0.5 font-medium text-text">{detailRev.actor}</p>
        </div>
        <div>
          <p class="text-text-muted">Dibuat</p>
          <p class="mt-0.5 font-mono text-text">{formatTimestamp(detailRev.created_at)}</p>
        </div>
      </div>

      <p class="text-xs text-text-muted">
        <span class="font-medium text-text">{detailRev.hosts.length}</span> host ·
        <span class="font-medium text-text">{detailRev.streams.length}</span> streams
      </p>

      <ul class="gx-inset max-h-60 space-y-1.5 overflow-y-auto p-3.5 font-mono text-xs text-text">
        {#each detailRev.hosts as h (h.hostname)}
          <li>{h.hostname} ({h.host_type}) → {h.upstream || h.redirect?.forward_domain || '404'}</li>
        {/each}
      </ul>

      <div class="gx-dialog-footer">
        <button type="button" onclick={onCloseDetail} class="gx-btn-outline">Tutup</button>
      </div>
    </div>
  {/if}
</ModalShell>

<ConfirmAlert
  open={rollbackId !== null}
  title="Aktifkan Rollback ke Revisi Ini?"
  body={rollbackId ? `Revisi ${rollbackId} akan dijadikan konfigurasi aktif yang melayani trafik.` : ''}
  confirmLabel="Aktifkan Rollback"
  onConfirm={onConfirmRollback}
  onCancel={onCancelRollback}
/>
