<script lang="ts">
  import type { HostDraft, RevisionDiff, StreamView } from '../types';
  import ConfirmAlert from '../ui/ConfirmAlert.svelte';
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
</script>

{#if reviewOpen && pendingId}
  <section aria-labelledby="review-heading" class="gx-card space-y-3 p-5">
    <h2 id="review-heading" class="text-base font-semibold">Tinjau selisih sebelum menerapkan</h2>
    <p class="text-sm text-text-muted">
      Revisi <span class="gx-chip-mono">{pendingId}</span> tersimpan, belum melayani trafik.
    </p>
    <pre class="gx-inset overflow-x-auto p-3.5 font-mono text-xs">{formatRevisionDiff(pendingDiff, servingRevision, drafts, streamDrafts).join('\n')}</pre>
    <div class="flex flex-wrap gap-2">
      <button type="button" onclick={onRequestApply} disabled={busy} class="gx-btn-primary">
        Terapkan revisi
      </button>
      <button type="button" onclick={onDismissReview} class="gx-btn-outline">
        Tunda dulu
      </button>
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
