<script lang="ts">
  import type { HostDraft, RevisionDiff, StreamView } from '../types';
  import ConfirmAlert from '../ui/ConfirmAlert.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import { formatRevisionDiff } from './host-utils';

  interface Props {
    reviewOpen: boolean;
    pendingId: string | null;
    pendingDiff: RevisionDiff | null;
    servingRevision: string | null;
    drafts: HostDraft[];
    streamDrafts: StreamView[];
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
    pendingDiff,
    servingRevision,
    drafts,
    streamDrafts,
    busy,
    confirmApply,
    onRequestApply,
    onDismissReview,
    onConfirmApply,
    onCancelApply,
  }: Props = $props();

  const diffLines = $derived(formatRevisionDiff(pendingDiff, servingRevision, drafts, streamDrafts));

  function lineClass(line: string): string {
    if (line.startsWith('+ ')) return 'gx-diff-added';
    if (line.startsWith('- ')) return 'gx-diff-removed';
    if (line.startsWith('~ ')) return 'gx-diff-changed';
    return 'bg-surface-inset text-text-muted';
  }
</script>

{#if reviewOpen && pendingId}
  <section aria-labelledby="review-heading" class="gx-card overflow-hidden">
    <div class="flex flex-wrap items-center justify-between gap-3 border-b border-hairline px-5 py-4">
      <div>
        <h2 id="review-heading" class="text-base font-medium text-text">
          Tinjau selisih sebelum menerapkan
        </h2>
        <p class="mt-0.5 text-xs text-text-muted">
          Trafik saat ini masih dilayani oleh
          <span class="font-mono text-text">{servingRevision ?? 'belum ada revisi'}</span>.
        </p>
      </div>
      <StatusBadge tone="warning" label="Kandidat" detail={pendingId} />
    </div>

    <div class="space-y-4 p-5">
      <ul class="space-y-1.5 font-mono text-xs">
        {#each diffLines as line, idx (`${idx}-${line}`)}
          <li class="rounded-[7px] px-3 py-2 break-all {lineClass(line)}">{line}</li>
        {/each}
      </ul>

      <div class="flex flex-wrap items-center gap-2 border-t border-hairline pt-4">
        <button type="button" onclick={onRequestApply} disabled={busy} class="gx-btn-primary">
          Terapkan revisi
        </button>
        <button type="button" onclick={onDismissReview} class="gx-btn-outline">
          Tunda dulu
        </button>
      </div>
    </div>
  </section>
{/if}

<ConfirmAlert
  open={confirmApply}
  title="Terapkan revisi sekarang?"
  body="Revisi ini akan menggantikan snapshot rute aktif untuk semua request baru."
  confirmLabel="Terapkan"
  onConfirm={onConfirmApply}
  onCancel={onCancelApply}
/>
