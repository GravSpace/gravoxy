<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { TrafficBucket } from './types';
  import { formatBucketTick, formatNumber } from './format';

  interface Props {
    buckets: TrafficBucket[];
    startTs: number;
    endTs: number;
    bucketSecs: number;
    windowLabel: string;
  }

  let { buckets, startTs, endTs, bucketSecs, windowLabel }: Props = $props();

  let hoverIdx = $state<number | null>(null);

  const slots = $derived.by(() => {
    const map = new Map<number, TrafficBucket>();
    for (const b of buckets) map.set(b.bucket_ts, b);
    const out: TrafficBucket[] = [];
    const first = Math.floor(startTs / bucketSecs) * bucketSecs;
    const last = Math.floor(endTs / bucketSecs) * bucketSecs;
    const maxSlots = 64;
    const total = Math.max(1, Math.floor((last - first) / bucketSecs) + 1);
    const step = total > maxSlots ? Math.ceil(total / maxSlots) * bucketSecs : bucketSecs;
    for (let t = first; t <= last; t += step) {
      let ok = 0;
      let warn = 0;
      let err = 0;
      for (let sub = t; sub < t + step && sub <= last; sub += bucketSecs) {
        const hit = map.get(sub);
        if (hit) {
          ok += hit.ok;
          warn += hit.warn;
          err += hit.err;
        }
      }
      out.push({ bucket_ts: t, ok, warn, err });
    }
    return out;
  });

  const maxTotal = $derived(
    Math.max(1, ...slots.map((s) => s.ok + s.warn + s.err)),
  );
  const totalRequests = $derived(
    slots.reduce((acc, s) => acc + s.ok + s.warn + s.err, 0),
  );
  const hovered = $derived(hoverIdx !== null ? slots[hoverIdx] ?? null : null);

  function barHeight(val: number): number {
    return (val / maxTotal) * 140;
  }

  const labelStep = $derived(Math.max(1, Math.ceil(slots.length / 6)));
</script>

<section class="gx-bento-tile gx-bento-tile-hero gx-bento-span-8 justify-between">
  <div class="gx-bento-header">
    <div>
      <h2 class="text-base font-medium text-text">{t('analytics.timeline.title')}</h2>
      <p class="mt-0.5 text-xs text-text-muted">
        {t('analytics.timeline.subtitle', { window: windowLabel, total: formatNumber(totalRequests) })}
      </p>
    </div>

    <div class="flex flex-wrap items-center gap-3 text-xs text-text-muted">
      <span class="inline-flex items-center gap-1.5">
        <span aria-hidden="true" class="size-2 rounded-full bg-accent"></span>
        <span>2xx/3xx</span>
      </span>
      <span class="inline-flex items-center gap-1.5">
        <span aria-hidden="true" class="size-2 rounded-full bg-status-warning"></span>
        <span>{t('analytics.timeline.blockedLegend')}</span>
      </span>
      <span class="inline-flex items-center gap-1.5">
        <span aria-hidden="true" class="size-2 rounded-full bg-status-danger"></span>
        <span>5xx</span>
      </span>
    </div>
  </div>

  <div class="mt-5">
    {#if totalRequests === 0}
      <div class="gx-inset flex h-44 items-center justify-center px-4 text-center text-sm text-text-muted">
        {t('analytics.timeline.empty', { window: windowLabel })}
      </div>
    {:else}
      <div class="relative">
        <svg
          viewBox="0 0 {Math.max(slots.length * 14, 280)} 148"
          preserveAspectRatio="none"
          role="img"
          aria-label={t('analytics.timeline.chartAria', { window: windowLabel })}
          class="h-40 w-full overflow-visible"
          onmouseleave={() => (hoverIdx = null)}
        >
          {#each [0, 0.5, 1] as ratio (ratio)}
            <line
              x1="0"
              x2={Math.max(slots.length * 14, 280)}
              y1={144 - ratio * 140}
              y2={144 - ratio * 140}
              stroke="var(--token-hairline)"
              stroke-dasharray={ratio === 0 ? undefined : '3 3'}
            />
          {/each}

          {#each slots as slot, idx (slot.bucket_ts)}
            {@const x = idx * 14 + 2}
            {@const okH = barHeight(slot.ok)}
            {@const warnH = barHeight(slot.warn)}
            {@const errH = barHeight(slot.err)}
            {@const isHover = hoverIdx === idx}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <g
              onmouseenter={() => (hoverIdx = idx)}
              style="opacity: {hoverIdx === null || isHover ? 1 : 0.45}; transition: opacity 120ms ease"
            >
              <rect x={idx * 14} y="0" width="14" height="148" fill="transparent" />
              {#if okH > 0}
                <rect x={x} y={144 - okH} width="10" height={okH} rx="2" fill="var(--token-accent)" />
              {/if}
              {#if warnH > 0}
                <rect
                  x={x}
                  y={144 - okH - warnH}
                  width="10"
                  height={warnH}
                  rx="2"
                  fill="var(--token-status-warning)"
                />
              {/if}
              {#if errH > 0}
                <rect
                  x={x}
                  y={144 - okH - warnH - errH}
                  width="10"
                  height={errH}
                  rx="2"
                  fill="var(--token-status-danger)"
                />
              {/if}
            </g>
          {/each}
        </svg>

        <div class="mt-2 flex items-center justify-between gap-2 font-mono text-[11px] tabular-nums text-text-muted">
          {#each slots as slot, idx (slot.bucket_ts)}
            {#if idx % labelStep === 0 || idx === slots.length - 1}
              <span>{formatBucketTick(slot.bucket_ts, bucketSecs)}</span>
            {/if}
          {/each}
        </div>

        <div class="mt-2 flex min-h-6 flex-wrap items-center justify-between gap-2 border-t border-hairline pt-2 font-mono text-xs text-text-muted tabular-nums">
          {#if hovered}
            <span class="text-text">{formatBucketTick(hovered.bucket_ts, bucketSecs)}</span>
            <span class="flex items-center gap-3">
              <span class="text-accent">ok {formatNumber(hovered.ok)}</span>
              <span class="text-status-warning">4xx {formatNumber(hovered.warn)}</span>
              <span class="text-status-danger">5xx {formatNumber(hovered.err)}</span>
            </span>
          {:else}
            <span>{t('analytics.timeline.peakBucket', { count: formatNumber(maxTotal) })}</span>
            <span>{t('analytics.timeline.hoverHint')}</span>
          {/if}
        </div>
      </div>
    {/if}
  </div>
</section>
