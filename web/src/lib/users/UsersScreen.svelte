<script lang="ts">
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import type { UserRole, UserView } from '../types';
  import BentoStatTile from '../ui/BentoStatTile.svelte';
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
      error = err instanceof Error ? err.message : 'Gagal memuat daftar user.';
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
      toast.success('Pengguna dihapus', { description: email });
    } catch (err) {
      error = err instanceof Error ? err.message : 'Gagal menghapus user.';
      deleteTarget = null;
    }
  }
</script>

<section class="gx-enter space-y-6">
  <PageHeader
    title="Users"
    subtitle="Kelola akun pengelola berbasis email, kata sandi Argon2id, dan peran RBAC."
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
          <span>Tambah user</span>
        </button>
      {/if}
    {/snippet}
  </PageHeader>

  <InlineError messages={error ? [error] : []} />

  {#if !isAdmin}
    <section class="gx-card p-6">
      <h2 class="text-base font-medium text-text">Akses Terbatas</h2>
      <p class="mt-1 text-sm text-text-muted">Hanya pengguna dengan peran Admin yang dapat mengelola akun.</p>
    </section>
  {:else}
    <div class="gx-bento">
      <BentoStatTile label="Admin" value={adminCount} meta="Akses penuh" icon="shield" tone="accent" />
      <BentoStatTile label="Operator" value={operatorCount} meta="Kelola host & TLS" icon="users" />
      <BentoStatTile label="Viewer" value={viewerCount} meta="Read-only" icon="eye" />
      <BentoStatTile label="Nonaktif" value={disabledCount} meta="Sesi dicabut" icon="lock" tone={disabledCount > 0 ? 'warning' : 'default'} />
    </div>

    <section class="gx-card overflow-hidden">
      <div class="flex items-center justify-between gap-3 border-b border-hairline px-5 py-4">
        <div class="flex items-center gap-2">
          <Icons name="users" size={16} class="text-accent" />
          <h2 class="text-base font-medium text-text">Daftar Pengguna</h2>
        </div>
        <span class="gx-chip-mono tabular-nums">{users.length} akun</span>
      </div>

      {#if loading}
        <p class="p-5 text-sm text-text-muted">Memuat pengguna…</p>
      {:else if users.length === 0}
        <p class="p-5 text-sm text-text-muted">Belum ada pengguna terdaftar.</p>
      {:else}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <div role="region" aria-label="Tabel pengguna" tabindex="0" class="gx-table-wrap">
          <table class="w-full border-collapse text-left text-sm">
            <thead>
              <tr>
                <th scope="col" class="gx-th">Pengguna</th>
                <th scope="col" class="gx-th">Peran</th>
                <th scope="col" class="gx-th">Status</th>
                <th scope="col" class="gx-th text-right">Aksi</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-hairline">
              {#each users as user (user.id)}
                <tr class="transition-colors hover:bg-surface">
                  <td class="gx-td">
                    <p class="font-medium text-text">
                      {user.display_name}
                      {#if user.id === currentUserId}
                        <span class="ml-1.5 text-xs text-text-muted">(Anda)</span>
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
                      label={user.disabled ? 'Nonaktif' : 'Aktif'}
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
                        Edit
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
                        Reset password
                      </button>
                      {#if user.id !== currentUserId}
                        <button
                          type="button"
                          onclick={() => (deleteTarget = user)}
                          class="gx-btn-ghost-danger"
                        >
                          Hapus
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
  title="Hapus Pengguna?"
  body={deleteTarget ? `Akun "${deleteTarget.email}" dan seluruh sesi aktifnya akan dihapus.` : ''}
  confirmLabel="Hapus user"
  danger
  onConfirm={confirmDelete}
  onCancel={() => (deleteTarget = null)}
/>
