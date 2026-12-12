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
    success: 'text-status-success bg-status-success-bg border-hairline',
    warning: 'text-status-warning bg-status-warning-bg border-hairline',
    danger: 'text-status-danger bg-status-danger-bg border-hairline',
    neutral: 'text-text-muted bg-surface-inset border-hairline',
  };
</script>

<span
  class="inline-flex max-w-full items-center gap-1.5 rounded-[7px] border px-2.5 py-1 text-xs font-medium tabular-nums {toneClass[tone]}"
>
  <span aria-hidden="true" class="size-1.5 shrink-0 rounded-full bg-current"></span>
  <span class="shrink-0">{label}</span>
  {#if detail && shortDetail}
    <span class="font-mono" title={detail}>
      <span aria-hidden="true">{shortDetail}</span>
      <span class="sr-only">{detail}</span>
    </span>
  {/if}
</span>
