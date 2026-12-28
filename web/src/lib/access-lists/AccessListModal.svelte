<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import { t } from '../i18n/index.svelte';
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
    if (!cleanName) errs.push(t('acl.modal.errName'));

    const cleanClients = clients
      .map((c) => ({ action: c.action, cidr: c.cidr.trim() }))
      .filter((c) => c.cidr.length > 0);
    const cleanUsers = authUsers
      .map((u) => ({ username: u.username.trim(), password: u.password, existing: u.existing }))
      .filter((u) => u.username.length > 0);

    for (const u of cleanUsers) {
      if (!u.existing && u.password.length < 6) {
        errs.push(t('acl.modal.errPwCreate', { user: u.username }));
      } else if (u.existing && u.password.length > 0 && u.password.length < 6) {
        errs.push(t('acl.modal.errPwUpdate', { user: u.username }));
      }
    }
    if (cleanClients.length === 0 && cleanUsers.length === 0) {
      errs.push(t('acl.modal.errEmpty'));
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
      errors = [err instanceof Error ? err.message : t('acl.modal.saveError')];
    } finally {
      saving = false;
    }
  }
</script>

<ModalShell
  bind:open
  icon="lock"
  title={editing ? t('acl.modal.editTitle', { name: editing.name }) : t('acl.modal.addTitle')}
  description={t('acl.modal.desc')}
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  <form onsubmit={submit} class="space-y-4">
    <InlineError messages={errors} />

    <Field>
      <FieldLabel for="acl-name" class="block text-sm font-medium">{t('acl.modal.nameLabel')}</FieldLabel>
      <Input id="acl-name" bind:value={name} placeholder={t('acl.modal.namePlaceholder')} class="gx-input mt-1" />
    </Field>

    <div class="gx-switch-group">
      <div class="gx-switch-row">
        <div>
          <p class="text-sm font-medium">{t('acl.satisfyAny')}</p>
          <p class="text-xs text-text-muted">{t('acl.modal.satisfyAnyDesc')}</p>
        </div>
        <Switch checked={satisfyAny} onCheckedChange={(v) => (satisfyAny = v)} aria-label={t('acl.satisfyAny')}>
          <SwitchThumb />
        </Switch>
      </div>
      <div class="gx-switch-row">
        <div>
          <p class="text-sm font-medium">{t('acl.modal.passAuth')}</p>
          <p class="text-xs text-text-muted">{t('acl.modal.passAuthDesc')}</p>
        </div>
        <Switch checked={passAuth} onCheckedChange={(v) => (passAuth = v)} aria-label={t('acl.modal.passAuth')}>
          <SwitchThumb />
        </Switch>
      </div>
    </div>

    <div class="space-y-2.5 border-t border-hairline pt-4">
      <div class="flex items-center justify-between gap-2">
        <span class="text-[13px] font-medium text-text">{t('acl.modal.ipSection')}</span>
        <button
          type="button"
          onclick={() => (clients = [...clients, { action: 'allow', cidr: '' }])}
          class="gx-btn-outline"
        >
          <Icons name="plus" size={14} />
          <span>{t('acl.modal.addRule')}</span>
        </button>
      </div>
      {#each clients as rule, idx (idx)}
        <div class="flex flex-wrap items-center gap-2">
          <SelectField
            ariaLabel={t('acl.modal.ipActionAria')}
            bind:value={rule.action}
            options={ipActionOptions}
            class="w-28"
          />
          <input
            type="text"
            aria-label={t('acl.modal.cidrAria')}
            bind:value={rule.cidr}
            placeholder={t('acl.modal.cidrPlaceholder')}
            class="gx-input flex-1 bg-surface-raised font-mono"
          />
          <button
            type="button"
            onclick={() => (clients = clients.filter((_, i) => i !== idx))}
            class="gx-btn-ghost-danger"
          >
            {t('common.delete')}
          </button>
        </div>
      {/each}
    </div>

    <div class="space-y-2.5 border-t border-hairline pt-4">
      <div class="flex items-center justify-between gap-2">
        <span class="text-[13px] font-medium text-text">{t('acl.modal.authSection')}</span>
        <button
          type="button"
          onclick={() => (authUsers = [...authUsers, { username: '', password: '', existing: false }])}
          class="gx-btn-outline"
        >
          <Icons name="plus" size={14} />
          <span>{t('acl.modal.addAccount')}</span>
        </button>
      </div>
      {#each authUsers as user, idx (idx)}
        <div class="flex flex-wrap items-center gap-2">
          <input
            type="text"
            aria-label={t('acl.modal.usernameAria')}
            bind:value={user.username}
            placeholder="username"
            class="gx-input flex-1 bg-surface-raised"
          />
          <input
            type="password"
            aria-label={t('acl.modal.passwordAria')}
            bind:value={user.password}
            placeholder={user.existing ? t('acl.modal.passwordKeep') : t('acl.modal.passwordMin')}
            class="gx-input flex-1 bg-surface-raised"
          />
          <button
            type="button"
            onclick={() => (authUsers = authUsers.filter((_, i) => i !== idx))}
            class="gx-btn-ghost-danger"
          >
            {t('common.delete')}
          </button>
        </div>
      {/each}
    </div>

    <FieldDescription class="text-xs text-text-muted">
      {t('acl.modal.hint')}
    </FieldDescription>

    <div class="gx-dialog-footer">
      <button type="button" onclick={onClose} class="gx-btn-outline">{t('common.cancel')}</button>
      <button type="submit" disabled={saving} class="gx-btn-primary">
        {saving ? t('acl.modal.saving') : t('acl.modal.save')}
      </button>
    </div>
  </form>
</ModalShell>
