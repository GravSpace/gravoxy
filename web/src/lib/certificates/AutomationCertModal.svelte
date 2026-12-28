<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import * as api from '../api';
  import type { CredentialView } from '../types';
  import InlineError from '../ui/InlineError.svelte';
  import ModalShell from '../ui/ModalShell.svelte';
  import SelectField from '../ui/SelectField.svelte';
  import { t } from '../i18n/index.svelte';
  import { getAutomationModeOptions, getOriginValidityOptions } from './cert-options';

  type AutomationMode = 'letsencrypt_http01' | 'letsencrypt_dns_cf' | 'cloudflare_origin';

  interface Props {
    open: boolean;
    credentials: CredentialView[];
    onIssued: () => Promise<void>;
    onClose: () => void;
  }

  let { open = $bindable(), credentials, onIssued, onClose }: Props = $props();

  let mode = $state<AutomationMode>('letsencrypt_http01');
  let label = $state('');
  let domainsText = $state('');
  let credentialId = $state('');
  let autoRenew = $state(true);
  let validityDays = $state(5475);
  let saving = $state(false);
  let errors = $state<string[]>([]);

  const matchingCreds = $derived(
    mode === 'cloudflare_origin'
      ? credentials.filter((c) => c.provider === 'cloudflare_origin_key')
      : mode === 'letsencrypt_dns_cf'
        ? credentials.filter((c) => c.provider === 'cloudflare_dns_token')
        : [],
  );
  const showDnsFallback = $derived(
    mode === 'letsencrypt_http01' &&
      errors.some((e) => e.includes('404') || e.includes('unauthorized') || e.includes('https://')),
  );
  const automationModeOptions = $derived(getAutomationModeOptions());
  const originValidityOptions = $derived(getOriginValidityOptions());
  const credOptions = $derived([
    { value: '', label: t('certs.auto.selectCred') },
    ...matchingCreds.map((cred) => ({
      value: cred.id,
      label: cred.label,
      description: cred.zone_hint || undefined,
    })),
  ]);

  $effect(() => {
    if (!open) return;
    label = '';
    domainsText = '';
    credentialId = '';
    autoRenew = true;
    validityDays = 5475;
    saving = false;
    errors = [];
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    const errs: string[] = [];
    const domains = domainsText
      .split(/[,\n]/)
      .map((d) => d.trim().toLowerCase())
      .filter(Boolean);

    if (!label.trim()) errs.push(t('certs.auto.errLabel'));
    if (domains.length === 0) errs.push(t('certs.auto.errDomains'));
    if (mode === 'letsencrypt_http01' && domains.some((d) => d.startsWith('*.'))) {
      errs.push(t('certs.auto.errWildcard'));
    }
    if (mode !== 'letsencrypt_http01' && !credentialId) {
      errs.push(t('certs.auto.errCred'));
    }
    if (errs.length > 0) {
      errors = errs;
      return;
    }

    saving = true;
    errors = [];
    try {
      if (mode === 'cloudflare_origin') {
        await api.issueCloudflareOrigin({
          label: label.trim(),
          domains,
          credential_id: credentialId,
          validity_days: Number(validityDays),
        });
      } else {
        await api.issueLetsEncrypt({
          label: label.trim(),
          domains,
          mode: mode === 'letsencrypt_http01' ? 'http01' : 'dns01_cloudflare',
          credential_id: mode === 'letsencrypt_dns_cf' ? credentialId : null,
          auto_renew: autoRenew,
        });
      }
      await onIssued();
      onClose();
    } catch (err) {
      errors = [err instanceof Error ? err.message : t('certs.auto.errIssue')];
    } finally {
      saving = false;
    }
  }
</script>

<ModalShell
  bind:open
  icon="shield"
  title={t('certs.auto.title')}
  description={t('certs.auto.desc')}
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  <form onsubmit={submit} class="space-y-4">
    <InlineError messages={errors} />

    {#if showDnsFallback}
      <div class="gx-inset flex flex-wrap items-center justify-between gap-3 p-3 text-xs text-text-muted">
        <p class="flex-1 leading-relaxed">
          {t('certs.auto.dnsFallbackDesc')}
        </p>
        <button
          type="button"
          onclick={() => {
            mode = 'letsencrypt_dns_cf';
            credentialId = '';
            errors = [];
          }}
          class="gx-btn-outline shrink-0"
        >
          {t('certs.auto.switchToDns')}
        </button>
      </div>
    {/if}

    <div>
      <label for="auto-mode" class="block text-sm font-medium">{t('certs.auto.method')}</label>
      <div class="mt-1">
        <SelectField
          id="auto-mode"
          value={mode}
          options={automationModeOptions}
          onChange={(next) => {
            mode = next as AutomationMode;
            credentialId = '';
          }}
        />
      </div>
    </div>

    <div class="gx-callout-note">
      {#if mode === 'letsencrypt_http01'}
        {t('certs.auto.noteHttp01')}
      {:else if mode === 'letsencrypt_dns_cf'}
        {t('certs.auto.noteDns01')}
      {:else}
        {t('certs.auto.noteOrigin')}
      {/if}
    </div>

    <Field>
      <FieldLabel for="auto-label" class="block text-sm font-medium">{t('certs.auto.label')}</FieldLabel>
      <Input id="auto-label" bind:value={label} placeholder="app.example.com" class="gx-input mt-1" />
    </Field>

    <Field>
      <FieldLabel for="auto-domains" class="block text-sm font-medium">{t('certs.auto.domains')}</FieldLabel>
      <Input
        id="auto-domains"
        bind:value={domainsText}
        placeholder={mode === 'letsencrypt_http01' ? 'app.example.com' : 'example.com, *.example.com'}
        class="gx-input mt-1 font-mono"
      />
      <FieldDescription class="mt-1 text-xs text-text-muted">
        {#if mode === 'letsencrypt_http01'}
          {t('certs.auto.domainsHttp01Hint')}
        {:else}
          {t('certs.auto.domainsWildcardHint')}
        {/if}
      </FieldDescription>
    </Field>

    {#if mode !== 'letsencrypt_http01'}
      <div>
        <label for="auto-cred" class="block text-sm font-medium">{t('certs.auto.cred')}</label>
        <div class="mt-1">
          <SelectField id="auto-cred" bind:value={credentialId} options={credOptions} />
        </div>
      </div>
    {/if}

    {#if mode === 'cloudflare_origin'}
      <div>
        <label for="origin-days" class="block text-sm font-medium">{t('certs.auto.validity')}</label>
        <div class="mt-1">
          <SelectField
            id="origin-days"
            value={String(validityDays)}
            options={originValidityOptions}
            onChange={(next) => (validityDays = Number(next))}
          />
        </div>
      </div>
    {:else}
      <div class="gx-switch-group">
        <div class="gx-switch-row">
          <div>
            <p class="text-sm font-medium">{t('certs.auto.autoRenew')}</p>
            <p class="text-xs text-text-muted">{t('certs.auto.autoRenewDesc')}</p>
          </div>
          <Switch checked={autoRenew} onCheckedChange={(v) => (autoRenew = v)} aria-label={t('certs.auto.autoRenew')}>
            <SwitchThumb />
          </Switch>
        </div>
      </div>
    {/if}

    <div class="gx-dialog-footer">
      <button type="button" onclick={onClose} class="gx-btn-outline">{t('common.cancel')}</button>
      <button type="submit" disabled={saving} class="gx-btn-primary">
        {saving ? t('certs.auto.submitting') : t('certs.auto.submit')}
      </button>
    </div>
  </form>
</ModalShell>
