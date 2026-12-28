<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import * as api from '../api';
  import { t } from '../i18n/index.svelte';
  import type { UserRole, UserView } from '../types';
  import InlineError from '../ui/InlineError.svelte';
  import ModalShell from '../ui/ModalShell.svelte';
  import PasswordField from '../ui/PasswordField.svelte';
  import SelectField from '../ui/SelectField.svelte';

  const roleOptions = $derived([
    {
      value: 'admin',
      label: t('role.admin'),
      description: t('users.modal.roleAdminDesc'),
    },
    {
      value: 'operator',
      label: t('role.operator'),
      description: t('users.modal.roleOperatorDesc'),
    },
    {
      value: 'viewer',
      label: t('role.viewer'),
      description: t('users.modal.roleViewerDesc'),
    },
  ]);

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
      ? t('users.modal.createTitle')
      : mode === 'password'
        ? t('users.modal.resetTitle', { email: target?.email ?? '' })
        : t('users.modal.editTitle', { email: target?.email ?? '' }),
  );

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    const errs: string[] = [];

    if (mode !== 'password') {
      if (!email.trim() || !email.includes('@')) errs.push(t('users.modal.errEmail'));
      if (!displayName.trim()) errs.push(t('users.modal.errName'));
    }
    if ((mode === 'create' || mode === 'password') && password.length < 12) {
      errs.push(t('users.modal.errPwMin'));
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
      errors = [err instanceof Error ? err.message : t('users.modal.errSave')];
    } finally {
      saving = false;
    }
  }
</script>

<ModalShell
  bind:open
  icon="users"
  title={modalTitle}
  description={mode === 'password' ? t('users.modal.resetDesc') : undefined}
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  <form onsubmit={submit} class="space-y-4">
    <InlineError messages={errors} />

    {#if mode !== 'password'}
      <Field>
        <FieldLabel for="user-email" class="block text-sm font-medium">{t('users.modal.email')}</FieldLabel>
        <Input id="user-email" type="email" bind:value={email} placeholder="ops@company.com" class="gx-input mt-1" />
      </Field>

      <Field>
        <FieldLabel for="user-name" class="block text-sm font-medium">{t('users.modal.displayName')}</FieldLabel>
        <Input id="user-name" bind:value={displayName} placeholder={t('users.modal.displayNamePlaceholder')} class="gx-input mt-1" />
      </Field>

      <div>
        <label for="user-role" class="block text-sm font-medium">{t('users.modal.role')}</label>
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
            <p class="text-sm font-medium">{t('users.modal.disableTitle')}</p>
            <p class="text-xs text-text-muted">{t('users.modal.disableDesc')}</p>
          </div>
          <Switch checked={disabled} onCheckedChange={(v) => (disabled = v)} aria-label={t('users.modal.disableAria')}>
            <SwitchThumb />
          </Switch>
        </div>
      </div>
    {/if}

    {#if mode === 'create' || mode === 'password'}
      <Field>
        <FieldLabel for="user-password" class="block text-sm font-medium">{t('users.modal.newPassword')}</FieldLabel>
        <PasswordField
          id="user-password"
          bind:value={password}
          autoComplete="new-password"
          toggleLabel={t('users.modal.togglePassword')}
        />
        <FieldDescription class="mt-1 text-xs text-text-muted">{t('users.modal.passwordHint')}</FieldDescription>
      </Field>
    {/if}

    <div class="gx-dialog-footer">
      <button type="button" onclick={onClose} class="gx-btn-outline">{t('common.cancel')}</button>
      <button type="submit" disabled={saving} class="gx-btn-primary">
        {saving ? t('users.modal.saving') : mode === 'password' ? t('users.modal.submitReset') : t('users.modal.submitSave')}
      </button>
    </div>
  </form>
</ModalShell>
