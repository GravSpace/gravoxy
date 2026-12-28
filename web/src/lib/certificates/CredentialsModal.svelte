<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import * as api from '../api';
  import { t } from '../i18n/index.svelte';
  import type { CredentialProvider, CredentialView } from '../types';
  import InlineError from '../ui/InlineError.svelte';
  import ModalShell from '../ui/ModalShell.svelte';
  import PasswordField from '../ui/PasswordField.svelte';
  import SelectField from '../ui/SelectField.svelte';

  const providerOptions = $derived([
    {
      value: 'cloudflare_dns_token',
      label: t('certs.creds.dnsLabel'),
      description: t('certs.creds.dnsDesc'),
    },
    {
      value: 'cloudflare_origin_key',
      label: t('certs.creds.originLabel'),
      description: t('certs.creds.originDesc'),
    },
  ]);

  interface Props {
    open: boolean;
    credentials: CredentialView[];
    onChanged: () => Promise<void>;
    onClose: () => void;
  }

  let { open = $bindable(), credentials, onChanged, onClose }: Props = $props();

  let provider = $state<CredentialProvider>('cloudflare_dns_token');
  let label = $state('');
  let secret = $state('');
  let zoneHint = $state('');
  let busy = $state(false);
  let errors = $state<string[]>([]);

  $effect(() => {
    if (!open) return;
    provider = 'cloudflare_dns_token';
    label = '';
    secret = '';
    zoneHint = '';
    busy = false;
    errors = [];
  });

  async function addCredential(event: SubmitEvent) {
    event.preventDefault();
    const errs: string[] = [];
    if (!label.trim()) errs.push(t('certs.creds.errLabel'));
    if (secret.trim().length < 8) errs.push(t('certs.creds.errSecret'));
    if (errs.length > 0) {
      errors = errs;
      return;
    }

    busy = true;
    errors = [];
    try {
      await api.createCredential({
        provider,
        label: label.trim(),
        secret: secret.trim(),
        zone_hint: zoneHint.trim() || undefined,
      });
      label = '';
      secret = '';
      zoneHint = '';
      await onChanged();
    } catch (err) {
      errors = [err instanceof Error ? err.message : t('certs.creds.errSave')];
    } finally {
      busy = false;
    }
  }

  async function remove(id: string) {
    busy = true;
    errors = [];
    try {
      await api.deleteCredential(id);
      await onChanged();
    } catch (err) {
      errors = [err instanceof Error ? err.message : t('certs.creds.errDelete')];
    } finally {
      busy = false;
    }
  }
</script>

<ModalShell
  bind:open
  icon="key"
  title={t('certs.creds.title')}
  description={t('certs.creds.desc')}
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  <div class="space-y-5">
    <InlineError messages={errors} />

    {#if credentials.length > 0}
      <div class="space-y-2">
        <p class="text-sm font-medium">{t('certs.creds.stored')}</p>
        <ul class="gx-inset divide-y divide-hairline">
          {#each credentials as cred (cred.id)}
            <li class="flex flex-wrap items-center justify-between gap-2 px-3.5 py-2.5 text-sm">
              <div>
                <p class="font-medium">{cred.label}</p>
                <p class="text-xs text-text-muted">
                  {cred.provider === 'cloudflare_dns_token' ? 'DNS-01 API Token' : 'Origin CA Key'}
                  {cred.zone_hint ? ` · ${cred.zone_hint}` : ''}
                </p>
              </div>
              <button
                type="button"
                disabled={busy}
                onclick={() => remove(cred.id)}
                class="gx-btn-ghost-danger"
              >
                {t('common.delete')}
              </button>
            </li>
          {/each}
        </ul>
      </div>
    {/if}

    <form onsubmit={addCredential} class="space-y-4">
      <div class="border-b border-hairline pb-2">
        <p class="text-[13px] font-medium text-text">{t('certs.creds.addNew')}</p>
      </div>

      <div class="grid gap-3 sm:grid-cols-2">
        <div>
          <label for="cred-provider" class="block text-sm font-medium">{t('certs.creds.provider')}</label>
          <div class="mt-1">
            <SelectField
              id="cred-provider"
              value={provider}
              options={providerOptions}
              onChange={(next) => (provider = next as CredentialProvider)}
            />
          </div>
        </div>
        <Field>
          <FieldLabel for="cred-label" class="block text-sm font-medium">{t('certs.creds.label')}</FieldLabel>
          <Input id="cred-label" bind:value={label} placeholder="CF Zone DNS Edit" class="gx-input mt-1" />
        </Field>
      </div>

      <Field>
        <FieldLabel for="cred-secret" class="block text-sm font-medium">{t('certs.creds.secret')}</FieldLabel>
        <PasswordField
          id="cred-secret"
          bind:value={secret}
          placeholder="v1.0-..."
          mono
          toggleLabel={t('certs.creds.toggleSecret')}
        />
      </Field>

      <Field>
        <FieldLabel for="cred-zone" class="block text-sm font-medium">{t('certs.creds.zoneHint')}</FieldLabel>
        <Input id="cred-zone" bind:value={zoneHint} placeholder="example.com" class="gx-input mt-1" />
        <FieldDescription class="mt-1 text-xs text-text-muted">
          {t('certs.creds.zoneDesc')}
        </FieldDescription>
      </Field>

      <div class="gx-dialog-footer">
        <button type="button" onclick={onClose} class="gx-btn-outline">{t('common.close')}</button>
        <button type="submit" disabled={busy} class="gx-btn-primary">
          {busy ? t('certs.creds.saving') : t('certs.creds.save')}
        </button>
      </div>
    </form>
  </div>
</ModalShell>
