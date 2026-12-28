<script lang="ts">
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import { t } from '../i18n/index.svelte';
  import type { AccessListView, UserRole } from '../types';
  import ConfirmAlert from '../ui/ConfirmAlert.svelte';
  import EmptyState from '../ui/EmptyState.svelte';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import AccessListModal, { type AccessListPayload } from './AccessListModal.svelte';

  interface Props {
    role: UserRole;
  }

  let { role }: Props = $props();

  let items = $state<AccessListView[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let modalOpen = $state(false);
  let editing = $state<AccessListView | null>(null);
  let deleteTarget = $state<AccessListView | null>(null);

  const readOnly = $derived(role === 'viewer');
  const totalIpRules = $derived(items.reduce((sum, item) => sum + item.clients.length, 0));
  const totalAuthUsers = $derived(items.reduce((sum, item) => sum + item.auth_usernames.length, 0));
  const satisfyAnyCount = $derived(items.filter((item) => item.satisfy_any).length);

  async function load() {
    loading = true;
    error = null;
    try {
      const res = await api.listAccessLists();
      items = res.access_lists;
    } catch (err) {
      const msg = err instanceof Error ? err.message : t('acl.loadError');
      error = msg;
      toast.error(msg);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void load();
  });

  async function handleSave(payload: AccessListPayload) {
    if (editing) {
      await api.updateAccessList(editing.id, payload);
      toast.success(t('acl.updatedToast'), { description: payload.name });
    } else {
      await api.createAccessList(payload);
      toast.success(t('acl.createdToast'), { description: payload.name });
    }
    modalOpen = false;
    await load();
  }

  async function handleDelete() {
    if (!deleteTarget) return;
    const name = deleteTarget.name;
    try {
      await api.deleteAccessList(deleteTarget.id);
      deleteTarget = null;
      await load();
      toast.success(t('acl.deletedToast'), { description: name });
    } catch (err) {
      toast.error(err instanceof Error ? err.message : t('acl.deleteError'));
      deleteTarget = null;
    }
  }
</script>

<section class="gx-enter space-y-6">
  <PageHeader
    title={t('acl.title')}
    subtitle={t('acl.subtitle')}
  >
    {#snippet actions()}
      {#if !readOnly}
        <button
          type="button"
          onclick={() => {
            editing = null;
            modalOpen = true;
          }}
          class="gx-btn-primary"
        >
          <Icons name="plus" size={16} />
          <span>{t('acl.add')}</span>
        </button>
      {/if}
    {/snippet}
  </PageHeader>

  <InlineError messages={error ? [error] : []} />

  <div class="gx-bento">
    <section class="gx-bento-tile gx-bento-tile-flush gx-bento-span-8 justify-between">
      <div class="gx-bento-header px-5 py-4">
        <div>
          <h2 class="text-sm font-medium text-text">{t('acl.coverageTitle')}</h2>
          <p class="mt-0.5 text-xs text-text-muted">{t('acl.coverageDesc')}</p>
        </div>
        <span class="font-mono text-xs tabular-nums text-text-subtle">{t('acl.listCount', { count: items.length })}</span>
      </div>
      <div class="gx-metric-strip">
        <div class="gx-metric-cell">
          <span class="text-xs text-text-muted">{t('acl.totalLists')}</span>
          <span class="mt-2 text-2xl font-medium leading-none tabular-nums text-text">{items.length}</span>
        </div>
        <div class="gx-metric-cell">
          <span class="text-xs text-text-muted">{t('acl.ipRules')}</span>
          <span class="mt-2 text-2xl font-medium leading-none tabular-nums text-text">{totalIpRules}</span>
        </div>
        <div class="gx-metric-cell">
          <span class="text-xs text-text-muted">{t('acl.authAccounts')}</span>
          <span class="mt-2 text-2xl font-medium leading-none tabular-nums text-text">{totalAuthUsers}</span>
        </div>
      </div>
    </section>

    <section class="gx-bento-tile gx-bento-span-4 justify-between gap-4">
      <h2 class="text-sm font-medium text-text">{t('acl.evalMode')}</h2>
      <div class="grid grid-cols-2 gap-4">
        <div>
          <p class="text-xs text-text-muted">{t('acl.satisfyAny')}</p>
          <p class="mt-1.5 text-2xl font-medium leading-none tabular-nums text-text">{satisfyAnyCount}</p>
        </div>
        <div>
          <p class="text-xs text-text-muted">{t('acl.satisfyAll')}</p>
          <p class="mt-1.5 text-2xl font-medium leading-none tabular-nums text-text">{items.length - satisfyAnyCount}</p>
        </div>
      </div>
      <p class="border-t border-hairline pt-3 text-xs leading-relaxed text-text-subtle">
        {t('acl.evalModeDesc')}
      </p>
    </section>
  </div>

  <section class="gx-card overflow-hidden">
    <div class="flex items-center justify-between gap-3 border-b border-hairline px-5 py-3.5">
      <h2 class="text-sm font-medium text-text">{t('acl.listTitle')}</h2>
      <span class="font-mono text-xs tabular-nums text-text-subtle">{t('acl.listCount', { count: items.length })}</span>
    </div>

    {#if loading}
      <p class="p-5 text-sm text-text-muted">{t('acl.loading')}</p>
    {:else if items.length === 0}
      <EmptyState
        icon="lock"
        title={t('acl.emptyTitle')}
        description={t('acl.emptyDesc')}
        actionLabel={readOnly ? undefined : t('acl.add')}
        onAction={readOnly ? undefined : () => { editing = null; modalOpen = true; }}
      />
    {:else}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div role="region" aria-label={t('acl.tableAria')} tabindex="0" class="gx-table-wrap">
        <table class="w-full border-collapse text-left text-sm">
          <thead>
            <tr>
              <th scope="col" class="gx-th">{t('acl.colName')}</th>
              <th scope="col" class="gx-th">{t('acl.colMode')}</th>
              <th scope="col" class="gx-th">{t('acl.colIpRules')}</th>
              <th scope="col" class="gx-th">{t('acl.colAuth')}</th>
              <th scope="col" class="gx-th text-right">{t('acl.colActions')}</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-hairline">
            {#each items as item (item.id)}
              <tr class="transition-colors hover:bg-surface">
                <td class="gx-td font-medium text-text">{item.name}</td>
                <td class="gx-td">
                  <StatusBadge
                    tone={item.satisfy_any ? 'neutral' : 'success'}
                    label={item.satisfy_any ? t('acl.satisfyAny') : t('acl.satisfyAll')}
                  />
                </td>
                <td class="gx-td">
                  {#if item.clients.length === 0}
                    <span class="text-text-muted">—</span>
                  {:else}
                    <div class="flex flex-wrap gap-1.5">
                      {#each item.clients as rule, idx (`${idx}-${rule.cidr}`)}
                        <span class="gx-chip-mono">{rule.action}:{rule.cidr}</span>
                      {/each}
                    </div>
                  {/if}
                </td>
                <td class="gx-td text-text-muted">
                  {item.auth_usernames.length > 0 ? item.auth_usernames.join(', ') : t('common.none')}
                </td>
                <td class="gx-td text-right">
                  {#if !readOnly}
                    <div class="inline-flex items-center gap-2">
                      <button
                        type="button"
                        onclick={() => {
                          editing = item;
                          modalOpen = true;
                        }}
                        class="gx-btn-outline"
                      >
                        {t('common.edit')}
                      </button>
                      <button
                        type="button"
                        onclick={() => (deleteTarget = item)}
                        class="gx-btn-ghost-danger"
                      >
                        {t('common.delete')}
                      </button>
                    </div>
                  {:else}
                    <span class="text-xs text-text-muted">{t('acl.readOnly')}</span>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>
</section>

<AccessListModal
  bind:open={modalOpen}
  {editing}
  onSave={handleSave}
  onClose={() => (modalOpen = false)}
/>

<ConfirmAlert
  open={deleteTarget !== null}
  title={t('acl.deleteTitle')}
  body={deleteTarget ? t('acl.deleteBody', { name: deleteTarget.name }) : ''}
  consequences={[t('acl.deleteConsequence')]}
  confirmLabel={t('acl.deleteConfirm')}
  danger
  onConfirm={handleDelete}
  onCancel={() => (deleteTarget = null)}
/>
