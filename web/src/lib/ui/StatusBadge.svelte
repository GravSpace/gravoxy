<script lang="ts">
  type Tone = 'success' | 'warning' | 'danger' | 'neutral';

  interface Props {
    tone: Tone;
    label: string;
    detail?: string;
  }

  let { tone, label, detail }: Props = $props();

  const shortDetail = $derived(
    detail === undefined
      ? undefined
      : detail.length <= 14
        ? detail
        : `${detail.slice(0, 8)}…${detail.slice(-4)}`,
  );

  const toneClass: Record<Tone, string> = {
    success: 'text-status-success border-hairline bg-surface-raised',
    warning: 'text-status-warning border-hairline bg-surface-raised',
    danger: 'text-status-danger border-hairline bg-surface-raised',
    neutral: 'text-text-muted border-hairline bg-surface-raised',
  };
</script>

<span
  class="inline-flex max-w-full items-center gap-1.5 rounded-control border px-2.5 py-1 text-xs font-medium tabular-nums {toneClass[tone]}"
>
  <span aria-hidden="true" class="size-1.5 shrink-0 rounded-full bg-current"></span>
  <span class="shrink-0">{label}</span>
  {#if detail && shortDetail}
    <span class="font-mono text-text-muted" title={detail}>
      <span aria-hidden="true">{shortDetail}</span>
      <span class="sr-only">{detail}</span>
    </span>
  {/if}
</span>
