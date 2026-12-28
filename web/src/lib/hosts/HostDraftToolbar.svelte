<script lang="ts">
  import { Tabs, TabsList, TabsTab } from '@ui-sdk/svelte/tabs';
  import { t } from '../i18n/index.svelte';
  import Icons from '../ui/Icons.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import type { WorkflowState } from './host-diff';

  interface Props {
    panelView: 'draft' | 'serving';
    onPanelViewChange: (next: 'draft' | 'serving') => void;
    tab: string;
    draftCount: number;
    servingCount: number;
    workflowState: WorkflowState;
    dirty: boolean;
    readOnly: boolean;
    busy: boolean;
    onAddHost: () => void;
    onAddStream: () => void;
    onDiscard: () => void;
    onSave: () => void;
  }

  let {
    panelView,
    onPanelViewChange,
    tab,
    draftCount,
    servingCount,
    workflowState,
    dirty,
    readOnly,
    busy,
    onAddHost,
    onAddStream,
    onDiscard,
    onSave,
  }: Props = $props();

  const needsSave = $derived(workflowState === 'draft_dirty' || workflowState === 'candidate_stale');
  const saveLabel = $derived(
    busy
      ? t('hosts.toolbar.saving')
      : workflowState === 'candidate_stale'
        ? t('hosts.toolbar.updateRevision')
        : t('hosts.toolbar.saveRevision'),
  );
  const stepIndex = $derived(
    workflowState === 'synced' ? 0 : needsSave ? 1 : 2,
  );
</script>

<div class="border-b border-hairline px-5 py-3.5">
  <div class="flex flex-wrap items-center justify-between gap-3">
    <div class="flex flex-wrap items-center gap-3">
      <Tabs
        value={panelView}
        onValueChange={(next) => {
          if (next === 'draft' || next === 'serving') onPanelViewChange(next);
        }}
      >
        <TabsList aria-label={t('hosts.view.aria')}>
          <TabsTab value="draft">
            <span>{t('hosts.view.draft')}</span>
            <span class="ml-1.5 font-mono text-[11px] tabular-nums text-text-subtle">{draftCount}</span>
          </TabsTab>
          <TabsTab value="serving">
            <span>{t('hosts.view.serving')}</span>
            <span class="ml-1.5 font-mono text-[11px] tabular-nums text-text-subtle">{servingCount}</span>
          </TabsTab>
        </TabsList>
      </Tabs>

      {#if workflowState === 'draft_dirty'}
        <StatusBadge tone="warning" label={t('hosts.toolbar.unsaved')} />
      {:else if workflowState === 'candidate_ready'}
        <StatusBadge tone="success" label={t('hosts.toolbar.candidateReady')} />
      {:else if workflowState === 'candidate_stale'}
        <StatusBadge tone="warning" label={t('hosts.toolbar.candidateStale')} />
      {/if}
    </div>

    <div class="flex flex-wrap items-center gap-2">
      {#if tab === 'streams'}
        <button type="button" disabled={readOnly} onclick={onAddStream} class="gx-btn-outline">
          <Icons name="plus" size={16} />
          <span>{t('hosts.toolbar.addStream')}</span>
        </button>
      {:else}
        <button type="button" disabled={readOnly} onclick={onAddHost} class="gx-btn-outline">
          <Icons name="plus" size={16} />
          <span>{t('hosts.toolbar.addHost')}</span>
        </button>
      {/if}

      {#if dirty}
        <button type="button" disabled={busy} onclick={onDiscard} class="gx-btn-outline">
          {t('hosts.toolbar.discard')}
        </button>
      {/if}

      <button
        type="button"
        disabled={!needsSave || readOnly || busy}
        onclick={onSave}
        class={needsSave ? 'gx-btn-primary' : 'gx-btn-outline'}
      >
        {saveLabel}
      </button>
    </div>
  </div>

  {#if workflowState !== 'synced'}
    <ol
      aria-label={t('hosts.step.aria')}
      class="mt-3 flex flex-wrap items-center gap-x-2 gap-y-1 border-t border-hairline pt-2.5 text-xs"
    >
      <li class="inline-flex items-center gap-1.5 {stepIndex >= 1 ? 'font-medium text-text' : 'text-text-subtle'}">
        <span aria-hidden="true" class="size-1.5 rounded-full {stepIndex === 1 ? 'bg-status-warning' : 'bg-status-success'}"></span>
        <span>{t('hosts.step.draft')}</span>
      </li>
      <li aria-hidden="true" class="text-text-subtle">/</li>
      <li class="inline-flex items-center gap-1.5 {stepIndex >= 2 ? 'font-medium text-text' : 'text-text-subtle'}">
        <span aria-hidden="true" class="size-1.5 rounded-full {stepIndex === 2 ? 'bg-accent' : 'bg-border'}"></span>
        <span>{t('hosts.step.review')}</span>
      </li>
      <li aria-hidden="true" class="text-text-subtle">/</li>
      <li class="inline-flex items-center gap-1.5 text-text-subtle">
        <span aria-hidden="true" class="size-1.5 rounded-full bg-border"></span>
        <span>{t('hosts.step.apply')}</span>
      </li>
    </ol>
  {/if}
</div>
