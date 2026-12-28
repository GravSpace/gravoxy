<script lang="ts">
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import { t } from '../i18n/index.svelte';
  import type { UserRole, UserView } from '../types';
  import ConfirmAlert from '../ui/ConfirmAlert.svelte';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import UserFormModal from './UserFormModal.svelte';

  interface Props {
    currentUserId: string;
    role: UserRole;
  }

  let { currentUserId, role }: Props = $props();

  let users = $state<UserView[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);

  let modalOpen = $state(false);
  let modalMode = $state<'create' | 'edit' | 'password'>('create');
  let modalTarget = $state<UserView | null>(null);
  let deleteTarget = $state<UserView | null>(null);

  const isAdmin = $derived(role === 'admin');
  const adminCount = $derived(users.filter((u) => u.role === 'admin').length);
  const operatorCount = $derived(users.filter((u) => u.role === 'operator').length);
  const viewerCount = $derived(users.filter((u) => u.role === 'viewer').length);
  const disabledCount = $derived(users.filter((u) => u.disabled).length);

  async function load() {
    if (!isAdmin) {
      loading = false;
      return;
    }
    loading = true;
    error = null;
    try {
      const res = await api.listUsers();
      users = res.users;
    } catch (err) {
      const msg = err instanceof Error ? err.message : t('users.loadError');
      error = msg;
      toast.error(msg);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void load();
  });

  async function confirmDelete() {
    if (!deleteTarget) return;
    const email = deleteTarget.email;
    try {
      await api.deleteUser(deleteTarget.id);
      deleteTarget = null;
      await load();
      toast.success(t('users.deletedToast'), { description: email });
    } catch (err) {
      toast.error(err instanceof Error ? err.message : t('users.deleteError'));
      deleteTarget = null;
    }
  }
</script>

<section class="gx-enter space-y-6">
  <PageHeader
    title={t('users.title')}
    subtitle={t('users.subtitle')}
  >
    {#snippet actions()}
      {#if isAdmin}
        <button
          type="button"
          onclick={() => {
            modalMode = 'create';
            modalTarget = null;
            modalOpen = true;
          }}
          class="gx-btn-primary"
        >
          <Icons name="plus" size={16} />
          <span>{t('users.add')}</span>
        </button>
      {/if}
    {/snippet}
  </PageHeader>

  <InlineError messages={error ? [error] : []} />

  {#if !isAdmin}
    <section class="gx-card p-6">
      <h2 class="text-base font-medium text-text">{t('users.restrictedTitle')}</h2>
      <p class="mt-1 text-sm text-text-muted">{t('users.restrictedDesc')}</p>
    </section>
  {:else}
    <div class="gx-bento">
      <section class="gx-bento-tile gx-bento-tile-hero gx-bento-span-7 justify-between gap-4">
        <div class="gx-bento-header">
          <div class="flex items-center gap-2.5">
            <span class="gx-bento-icon-box gx-bento-icon-box-accent">
              <Icons name="users" size={14} />
            </span>
            <div>
              <h2 class="text-sm font-medium text-text">{t('users.rbacTitle')}</h2>
              <p class="text-xs text-text-muted">{t('users.rbacDesc')}</p>
            </div>
          </div>
          <span class="gx-chip-mono tabular-nums">{t('users.accountCount', { count: users.length })}</span>
        </div>
        <div class="grid grid-cols-3 gap-3">
          <div class="gx-inset p-3">
            <p class="text-xs text-text-muted">{t('role.admin')}</p>
            <p class="mt-1.5 text-2xl font-medium leading-none tabular-nums text-accent">{adminCount}</p>
          </div>
          <div class="gx-inset p-3">
            <p class="text-xs text-text-muted">{t('role.operator')}</p>
            <p class="mt-1.5 text-2xl font-medium leading-none tabular-nums text-text">{operatorCount}</p>
          </div>
          <div class="gx-inset p-3">
            <p class="text-xs text-text-muted">{t('role.viewer')}</p>
            <p class="mt-1.5 text-2xl font-medium leading-none tabular-nums text-text">{viewerCount}</p>
          </div>
        </div>
      </section>

      <section class="gx-bento-tile gx-bento-span-5 justify-between gap-4">
        <div class="flex items-center justify-between gap-2">
          <span class="text-sm font-medium text-text">{t('users.securityTitle')}</span>
          <span class="gx-bento-icon-box">
            <Icons name="lock" size={14} />
          </span>
        </div>
        <div class="grid grid-cols-2 gap-3">
          <div class="gx-inset p-3">
            <p class="text-xs text-text-muted">{t('users.activeAccounts')}</p>
            <p class="mt-1.5 text-2xl font-medium leading-none tabular-nums text-status-success">{users.length - disabledCount}</p>
          </div>
          <div class="gx-inset p-3">
            <p class="text-xs text-text-muted">{t('users.disabledAccounts')}</p>
            <p class="mt-1.5 text-2xl font-medium leading-none tabular-nums {disabledCount > 0 ? 'text-status-warning' : 'text-text'}">{disabledCount}</p>
          </div>
        </div>
        <p class="text-xs text-text-muted">{t('users.securityDesc')}</p>
      </section>
    </div>

    <section class="gx-card overflow-hidden">
      <div class="flex items-center justify-between gap-3 border-b border-hairline px-5 py-4">
        <div class="flex items-center gap-2">
          <Icons name="users" size={16} class="text-accent" />
          <h2 class="text-base font-medium text-text">{t('users.listTitle')}</h2>
        </div>
        <span class="gx-chip-mono tabular-nums">{t('users.accountCount', { count: users.length })}</span>
      </div>

      {#if loading}
        <p class="p-5 text-sm text-text-muted">{t('users.loading')}</p>
      {:else if users.length === 0}
        <p class="p-5 text-sm text-text-muted">{t('users.empty')}</p>
      {:else}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <div role="region" aria-label={t('users.tableAria')} tabindex="0" class="gx-table-wrap">
          <table class="w-full border-collapse text-left text-sm">
            <thead>
              <tr>
                <th scope="col" class="gx-th">{t('users.colUser')}</th>
                <th scope="col" class="gx-th">{t('users.colRole')}</th>
                <th scope="col" class="gx-th">{t('users.colStatus')}</th>
                <th scope="col" class="gx-th text-right">{t('users.colActions')}</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-hairline">
              {#each users as user (user.id)}
                <tr class="transition-colors hover:bg-surface">
                  <td class="gx-td">
                    <p class="font-medium text-text">
                      {user.display_name}
                      {#if user.id === currentUserId}
                        <span class="ml-1.5 text-xs text-text-muted">{t('users.you')}</span>
                      {/if}
                    </p>
                    <p class="mt-0.5 font-mono text-xs text-text-muted">{user.email}</p>
                  </td>
                  <td class="gx-td">
                    <span class="gx-chip-mono capitalize">{user.role}</span>
                  </td>
                  <td class="gx-td">
                    <StatusBadge
                      tone={user.disabled ? 'danger' : 'success'}
                      label={user.disabled ? t('common.inactive') : t('common.active')}
                    />
                  </td>
                  <td class="gx-td text-right">
                    <div class="inline-flex flex-wrap justify-end gap-2">
                      <button
                        type="button"
                        onclick={() => {
                          modalMode = 'edit';
                          modalTarget = user;
                          modalOpen = true;
                        }}
                        class="gx-btn-outline"
                      >
                        {t('common.edit')}
                      </button>
                      <button
                        type="button"
                        onclick={() => {
                          modalMode = 'password';
                          modalTarget = user;
                          modalOpen = true;
                        }}
                        class="gx-btn-outline"
                      >
                        {t('users.resetPassword')}
                      </button>
                      {#if user.id !== currentUserId}
                        <button
                          type="button"
                          onclick={() => (deleteTarget = user)}
                          class="gx-btn-ghost-danger"
                        >
                          {t('common.delete')}
                        </button>
                      {/if}
                    </div>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>
  {/if}
</section>

<UserFormModal
  bind:open={modalOpen}
  mode={modalMode}
  target={modalTarget}
  onSaved={load}
  onClose={() => (modalOpen = false)}
/>

<ConfirmAlert
  open={deleteTarget !== null}
  title={t('users.deleteTitle')}
  body={deleteTarget ? t('users.deleteBody', { email: deleteTarget.email }) : ''}
  confirmLabel={t('users.deleteConfirm')}
  danger
  onConfirm={confirmDelete}
  onCancel={() => (deleteTarget = null)}
/>
