<script lang="ts">
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import type { AccessListView, UserRole } from '../types';
  import BentoStatTile from '../ui/BentoStatTile.svelte';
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
      error = err instanceof Error ? err.message : 'Gagal memuat Access Lists.';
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
      toast.success('Access List diperbarui', { description: payload.name });
    } else {
      await api.createAccessList(payload);
      toast.success('Access List ditambahkan', { description: payload.name });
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
      toast.success('Access List dihapus', { description: name });
    } catch (err) {
      error = err instanceof Error ? err.message : 'Gagal menghapus Access List.';
      deleteTarget = null;
    }
  }
</script>

<section class="gx-enter space-y-6">
  <PageHeader
    title="Access Lists"
    subtitle="Kebijakan kontrol akses berbasis IP/CIDR dan autentikasi Basic Auth per Proxy Host."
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
          <span>Tambah Access List</span>
        </button>
      {/if}
    {/snippet}
  </PageHeader>

  <InlineError messages={error ? [error] : []} />

  <div class="gx-bento">
    <BentoStatTile label="Total daftar" value={items.length} meta="Kebijakan ACL tersimpan" icon="lock" tone="accent" />
    <BentoStatTile label="Aturan IP/CIDR" value={totalIpRules} meta="Allow / Deny rule" icon="global" />
    <BentoStatTile label="Akun Basic Auth" value={totalAuthUsers} meta="Hash Argon2id" icon="user" />
    <BentoStatTile label="Mode evaluasi" value="{satisfyAnyCount} Any" meta="{items.length - satisfyAnyCount} Satisfy All" icon="shield" />
  </div>

  <section class="gx-card overflow-hidden">
    <div class="flex items-center justify-between gap-3 border-b border-hairline px-5 py-4">
      <div class="flex items-center gap-2">
        <Icons name="lock" size={16} class="text-accent" />
        <h2 class="text-base font-medium text-text">Daftar Access List</h2>
      </div>
      <span class="gx-chip-mono tabular-nums">{items.length} daftar</span>
    </div>

    {#if loading}
      <p class="p-5 text-sm text-text-muted">Memuat Access Lists…</p>
    {:else if items.length === 0}
      <EmptyState
        icon="lock"
        title="Belum ada Access List"
        description="Buat daftar aturan IP/CIDR dan akun Basic Auth untuk melindungi Proxy Host sensitif."
      />
    {:else}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div role="region" aria-label="Tabel Access Lists" tabindex="0" class="gx-table-wrap">
        <table class="w-full border-collapse text-left text-sm">
          <thead>
            <tr>
              <th scope="col" class="gx-th">Nama</th>
              <th scope="col" class="gx-th">Mode evaluasi</th>
              <th scope="col" class="gx-th">Aturan IP/CIDR</th>
              <th scope="col" class="gx-th">Akun Basic Auth</th>
              <th scope="col" class="gx-th text-right">Aksi</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-hairline">
            {#each items as item (item.id)}
              <tr class="transition-colors hover:bg-surface">
                <td class="gx-td font-medium text-text">{item.name}</td>
                <td class="gx-td">
                  <StatusBadge
                    tone={item.satisfy_any ? 'neutral' : 'success'}
                    label={item.satisfy_any ? 'Satisfy Any' : 'Satisfy All'}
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
                  {item.auth_usernames.length > 0 ? item.auth_usernames.join(', ') : 'Tidak ada'}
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
                        Edit
                      </button>
                      <button
                        type="button"
                        onclick={() => (deleteTarget = item)}
                        class="gx-btn-ghost-danger"
                      >
                        Hapus
                      </button>
                    </div>
                  {:else}
                    <span class="text-xs text-text-muted">Read-only</span>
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
  title="Hapus Access List?"
  body={deleteTarget ? `Access List "${deleteTarget.name}" akan dihapus permanen.` : ''}
  consequences={['Host yang memakai Access List ini harus diperbarui jika masih aktif.']}
  confirmLabel="Hapus Access List"
  danger
  onConfirm={handleDelete}
  onCancel={() => (deleteTarget = null)}
/>
