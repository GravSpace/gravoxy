<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { PasswordInput, PasswordInputControl, PasswordInputToggle } from '@ui-sdk/svelte/password-input';
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import * as api from '../api';
  import type { UserRole, UserView } from '../types';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import ModalShell from '../ui/ModalShell.svelte';
  import SelectField from '../ui/SelectField.svelte';

  const roleOptions = [
    {
      value: 'admin',
      label: 'Admin',
      description: 'Akses penuh termasuk Users & Settings',
    },
    {
      value: 'operator',
      label: 'Operator',
      description: 'Kelola Hosts, Access Lists, Sertifikat',
    },
    {
      value: 'viewer',
      label: 'Viewer',
      description: 'Hanya baca (Read-only)',
    },
  ];

  interface Props {
    open: boolean;
    mode: 'create' | 'edit' | 'password';
    target: UserView | null;
    onSaved: () => Promise<void>;
    onClose: () => void;
  }

  let { open = $bindable(), mode, target, onSaved, onClose }: Props = $props();

  let email = $state('');
  let displayName = $state('');
  let role = $state<UserRole>('operator');
  let disabled = $state(false);
  let password = $state('');
  let saving = $state(false);
  let errors = $state<string[]>([]);

  $effect(() => {
    if (!open) return;
    email = target?.email ?? '';
    displayName = target?.display_name ?? '';
    role = target?.role ?? 'operator';
    disabled = target?.disabled ?? false;
    password = '';
    saving = false;
    errors = [];
  });

  const modalTitle = $derived(
    mode === 'create'
      ? 'Tambah User Baru'
      : mode === 'password'
        ? `Reset Password: ${target?.email ?? ''}`
        : `Edit User: ${target?.email ?? ''}`,
  );

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    const errs: string[] = [];

    if (mode !== 'password') {
      if (!email.trim() || !email.includes('@')) errs.push('Masukkan alamat email yang valid.');
      if (!displayName.trim()) errs.push('Nama tampilan wajib diisi.');
    }
    if ((mode === 'create' || mode === 'password') && password.length < 12) {
      errs.push('Password minimal 12 karakter.');
    }
    if (errs.length > 0) {
      errors = errs;
      return;
    }

    saving = true;
    errors = [];
    try {
      if (mode === 'create') {
        await api.createUser({
          email: email.trim().toLowerCase(),
          display_name: displayName.trim(),
          role,
          password,
        });
      } else if (mode === 'edit' && target) {
        await api.updateUser(target.id, {
          email: email.trim().toLowerCase(),
          display_name: displayName.trim(),
          role,
          disabled,
        });
      } else if (mode === 'password' && target) {
        await api.resetUserPassword(target.id, password);
      }
      await onSaved();
      onClose();
    } catch (err) {
      errors = [err instanceof Error ? err.message : 'Gagal menyimpan data user.'];
    } finally {
      saving = false;
    }
  }
</script>

<ModalShell
  bind:open
  icon="users"
  title={modalTitle}
  description={mode === 'password' ? 'Mengubah password juga mencabut semua sesi aktif user tersebut.' : undefined}
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  <form onsubmit={submit} class="space-y-4">
    <InlineError messages={errors} />

    {#if mode !== 'password'}
      <Field>
        <FieldLabel for="user-email" class="block text-sm font-medium">Email</FieldLabel>
        <Input id="user-email" type="email" bind:value={email} placeholder="ops@company.com" class="gx-input mt-1" />
      </Field>

      <Field>
        <FieldLabel for="user-name" class="block text-sm font-medium">Nama Tampilan</FieldLabel>
        <Input id="user-name" bind:value={displayName} placeholder="Nama Operator" class="gx-input mt-1" />
      </Field>

      <div>
        <label for="user-role" class="block text-sm font-medium">Peran (Role)</label>
        <div class="mt-1">
          <SelectField
            id="user-role"
            value={role}
            options={roleOptions}
            onChange={(next) => (role = next as UserRole)}
          />
        </div>
      </div>
    {/if}

    {#if mode === 'edit'}
      <div class="gx-switch-group">
        <div class="gx-switch-row">
          <div>
            <p class="text-sm font-medium">Nonaktifkan Akun</p>
            <p class="text-xs text-text-muted">Mencabut sesi aktif dan menolak login baru</p>
          </div>
          <Switch checked={disabled} onCheckedChange={(v) => (disabled = v)} aria-label="Nonaktifkan user">
            <SwitchThumb />
          </Switch>
        </div>
      </div>
    {/if}

    {#if mode === 'create' || mode === 'password'}
      <Field>
        <FieldLabel for="user-password" class="block text-sm font-medium">Password Baru</FieldLabel>
        <PasswordInput bind:value={password} autoComplete="new-password" class="mt-1 flex items-center gap-2">
          <PasswordInputControl id="user-password" class="gx-input flex-1" />
          <PasswordInputToggle
            aria-label="Lihat atau sembunyikan password"
            class="gx-btn-outline min-w-11 px-2.5"
          >
            {#snippet children(state)}
              <Icons name={state.visible ? 'eye-off' : 'eye'} size={16} />
            {/snippet}
          </PasswordInputToggle>
        </PasswordInput>
        <FieldDescription class="mt-1 text-xs text-text-muted">Minimal 12 karakter.</FieldDescription>
      </Field>
    {/if}

    <div class="gx-dialog-footer">
      <button type="button" onclick={onClose} class="gx-btn-outline">Batal</button>
      <button type="submit" disabled={saving} class="gx-btn-primary">
        {saving ? 'Menyimpan…' : mode === 'password' ? 'Reset Password' : 'Simpan User'}
      </button>
    </div>
  </form>
</ModalShell>
