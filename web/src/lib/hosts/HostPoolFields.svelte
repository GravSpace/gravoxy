<script lang="ts">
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
    <label for="lb-strategy" class="text-sm font-medium">Algoritma</label>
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
        aria-label="Target upstream {idx + 1}"
        bind:value={target.upstream}
        placeholder="http://10.0.0.12:8080"
        class="gx-input flex-1 bg-surface-raised font-mono"
      />
      <input
        type="number"
        min="1"
        max="100"
        aria-label="Bobot target {idx + 1}"
        bind:value={target.weight}
        class="gx-input w-20 bg-surface-raised font-mono"
      />
      {#if lbTargets.length > 1}
        <button
          type="button"
          onclick={() => (lbTargets = lbTargets.filter((_, i) => i !== idx))}
          class="gx-btn-outline text-status-danger"
        >
          Hapus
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
    <span>Tambah target</span>
  </button>
  <InlineError messages={upstreamError ? [upstreamError] : []} />
</div>
