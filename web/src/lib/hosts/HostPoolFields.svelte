<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { LbStrategy } from '../types';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import SelectField from '../ui/SelectField.svelte';
  import { LB_STRATEGY_OPTIONS } from './host-form';

  interface Props {
    lbStrategy: LbStrategy;
    lbTargets: { upstream: string; weight: number }[];
    upstreamError?: string;
  }

  let {
    lbStrategy = $bindable(),
    lbTargets = $bindable(),
    upstreamError,
  }: Props = $props();
</script>

<div class="gx-inset flex flex-col gap-3 p-3.5">
  <div class="flex flex-wrap items-center justify-between gap-2">
    <label for="lb-strategy" class="text-sm font-medium">{t('hosts.pool.algorithm')}</label>
    <SelectField
      id="lb-strategy"
      value={lbStrategy}
      options={LB_STRATEGY_OPTIONS}
      align="end"
      class="w-48"
      onChange={(next) => (lbStrategy = next as LbStrategy)}
    />
  </div>

  {#each lbTargets as target, idx (idx)}
    <div class="flex flex-wrap items-center gap-2">
      <input
        aria-label={t('hosts.pool.targetAria', { index: idx + 1 })}
        bind:value={target.upstream}
        placeholder="http://10.0.0.12:8080"
        class="gx-input flex-1 bg-surface-raised font-mono"
      />
      <input
        type="number"
        min="1"
        max="100"
        aria-label={t('hosts.pool.weightAria', { index: idx + 1 })}
        bind:value={target.weight}
        class="gx-input w-20 bg-surface-raised font-mono"
      />
      {#if lbTargets.length > 1}
        <button
          type="button"
          onclick={() => (lbTargets = lbTargets.filter((_, i) => i !== idx))}
          class="gx-btn-outline text-status-danger"
        >
          {t('common.delete')}
        </button>
      {/if}
    </div>
  {/each}

  <button
    type="button"
    onclick={() => (lbTargets = [...lbTargets, { upstream: '', weight: 1 }])}
    class="gx-btn-outline w-fit"
  >
    <Icons name="plus" size={15} />
    <span>{t('hosts.pool.addTarget')}</span>
  </button>
  <InlineError messages={upstreamError ? [upstreamError] : []} />
</div>
