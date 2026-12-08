<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import type { AccessListView, IpRule } from '../types';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import ModalShell from '../ui/ModalShell.svelte';
  import SelectField from '../ui/SelectField.svelte';

  const ipActionOptions = [
    { value: 'allow', label: 'Allow' },
    { value: 'deny', label: 'Deny' },
  ];

  export interface AccessListPayload {
    name: string;
    satisfy_any: boolean;
    pass_auth: boolean;
    clients: IpRule[];
    auth_users: { username: string; password?: string }[];
  }

  interface Props {
    open: boolean;
    editing: AccessListView | null;
    onSave: (payload: AccessListPayload) => Promise<void>;
    onClose: () => void;
  }

  let { open = $bindable(), editing, onSave, onClose }: Props = $props();

  let name = $state('');
  let satisfyAny = $state(false);
  let passAuth = $state(false);
  let clients = $state<IpRule[]>([]);
  let authUsers = $state<{ username: string; password: string; existing: boolean }[]>([]);
  let saving = $state(false);
  let errors = $state<string[]>([]);

  $effect(() => {
    if (!open) return;
    name = editing?.name ?? '';
    satisfyAny = editing?.satisfy_any ?? false;
    passAuth = editing?.pass_auth ?? false;
    clients = editing ? editing.clients.map((c) => ({ ...c })) : [{ action: 'allow', cidr: '' }];
    authUsers = editing
      ? editing.auth_usernames.map((u) => ({ username: u, password: '', existing: true }))
      : [];
    errors = [];
    saving = false;
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    const errs: string[] = [];
    const cleanName = name.trim();
    if (!cleanName) errs.push('Nama Access List wajib diisi.');

    const cleanClients = clients
      .map((c) => ({ action: c.action, cidr: c.cidr.trim() }))
      .filter((c) => c.cidr.length > 0);
    const cleanUsers = authUsers
      .map((u) => ({ username: u.username.trim(), password: u.password, existing: u.existing }))
      .filter((u) => u.username.length > 0);

    for (const u of cleanUsers) {
      if (!u.existing && u.password.length < 6) {
        errs.push(`Password untuk "${u.username}" minimal 6 karakter.`);
      } else if (u.existing && u.password.length > 0 && u.password.length < 6) {
        errs.push(`Password baru untuk "${u.username}" minimal 6 karakter.`);
      }
    }
    if (cleanClients.length === 0 && cleanUsers.length === 0) {
      errs.push('Tambahkan minimal satu aturan IP/CIDR atau satu akun Basic Auth.');
    }
    if (errs.length > 0) {
      errors = errs;
      return;
    }

    saving = true;
    errors = [];
    try {
      await onSave({
        name: cleanName,
        satisfy_any: satisfyAny,
        pass_auth: passAuth,
        clients: cleanClients,
        auth_users: cleanUsers.map((u) =>
          u.password ? { username: u.username, password: u.password } : { username: u.username },
        ),
      });
    } catch (err) {
      errors = [err instanceof Error ? err.message : 'Gagal menyimpan Access List.'];
    } finally {
      saving = false;
    }
  }
</script>

<ModalShell
  bind:open
  icon="lock"
  title={editing ? `Edit Access List: ${editing.name}` : 'Tambah Access List'}
  description="Atur kontrol akses IP/CIDR dan autentikasi Basic Auth untuk Proxy Host."
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  <form onsubmit={submit} class="space-y-4">
    <InlineError messages={errors} />

    <Field>
      <FieldLabel for="acl-name" class="block text-sm font-medium">Nama Access List</FieldLabel>
      <Input id="acl-name" bind:value={name} placeholder="Internal VPN & Tim Ops" class="gx-input mt-1" />
    </Field>

    <div class="gx-switch-group">
      <div class="gx-switch-row">
        <div>
          <p class="text-sm font-medium">Satisfy Any</p>
          <p class="text-xs text-text-muted">Lolos jika salah satu IP atau Auth cocok</p>
        </div>
        <Switch checked={satisfyAny} onCheckedChange={(v) => (satisfyAny = v)} aria-label="Satisfy Any">
          <SwitchThumb />
        </Switch>
      </div>
      <div class="gx-switch-row">
        <div>
          <p class="text-sm font-medium">Pass Auth Header</p>
          <p class="text-xs text-text-muted">Teruskan Authorization ke upstream</p>
        </div>
        <Switch checked={passAuth} onCheckedChange={(v) => (passAuth = v)} aria-label="Pass Auth Header">
          <SwitchThumb />
        </Switch>
      </div>
    </div>

    <div class="gx-inset space-y-2.5 p-3.5">
      <div class="flex items-center justify-between gap-2">
        <span class="text-sm font-medium">Aturan IP / CIDR</span>
        <button
          type="button"
          onclick={() => (clients = [...clients, { action: 'allow', cidr: '' }])}
          class="gx-btn-outline"
        >
          <Icons name="plus" size={15} />
          <span>Tambah Aturan</span>
        </button>
      </div>
      {#each clients as rule, idx (idx)}
        <div class="flex flex-wrap items-center gap-2">
          <SelectField
            ariaLabel="Aksi IP"
            bind:value={rule.action}
            options={ipActionOptions}
            class="w-28"
          />
          <input
            type="text"
            aria-label="CIDR atau IP"
            bind:value={rule.cidr}
            placeholder="10.0.0.0/8 atau 192.168.1.50"
            class="gx-input flex-1 bg-surface-raised font-mono"
          />
          <button
            type="button"
            onclick={() => (clients = clients.filter((_, i) => i !== idx))}
            class="gx-btn-outline text-status-danger"
          >
            Hapus
          </button>
        </div>
      {/each}
    </div>

    <div class="gx-inset space-y-2.5 p-3.5">
      <div class="flex items-center justify-between gap-2">
        <span class="text-sm font-medium">Akun Basic Auth</span>
        <button
          type="button"
          onclick={() => (authUsers = [...authUsers, { username: '', password: '', existing: false }])}
          class="gx-btn-outline"
        >
          <Icons name="plus" size={15} />
          <span>Tambah Akun</span>
        </button>
      </div>
      {#each authUsers as user, idx (idx)}
        <div class="flex flex-wrap items-center gap-2">
          <input
            type="text"
            aria-label="Username Basic Auth"
            bind:value={user.username}
            placeholder="username"
            class="gx-input flex-1 bg-surface-raised"
          />
          <input
            type="password"
            aria-label="Password Basic Auth"
            bind:value={user.password}
            placeholder={user.existing ? 'Kosongkan untuk pertahankan' : 'Password (min 6)'}
            class="gx-input flex-1 bg-surface-raised"
          />
          <button
            type="button"
            onclick={() => (authUsers = authUsers.filter((_, i) => i !== idx))}
            class="gx-btn-outline text-status-danger"
          >
            Hapus
          </button>
        </div>
      {/each}
    </div>

    <FieldDescription class="text-xs text-text-muted">
      Perubahan Access List langsung berlaku pada snapshot aktif setelah disimpan atau diaktifkan ulang.
    </FieldDescription>

    <div class="gx-dialog-footer">
      <button type="button" onclick={onClose} class="gx-btn-outline">Batal</button>
      <button type="submit" disabled={saving} class="gx-btn-primary">
        {saving ? 'Menyimpan…' : 'Simpan Access List'}
      </button>
    </div>
  </form>
</ModalShell>
