<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { Textarea } from '@ui-sdk/svelte/textarea';
  import * as api from '../api';
  import { t } from '../i18n/index.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import ModalShell from '../ui/ModalShell.svelte';
  import SelectField from '../ui/SelectField.svelte';

  const providerOptions = [
    { value: 'manual', label: 'Manual PEM' },
    { value: 'cloudflare_origin', label: 'Cloudflare Origin CA (Import)' },
  ];

  interface Props {
    open: boolean;
    onImported: () => Promise<void>;
    onClose: () => void;
  }

  let { open = $bindable(), onImported, onClose }: Props = $props();

  let label = $state('');
  let certificatePem = $state('');
  let keyPem = $state('');
  let provider = $state<'manual' | 'cloudflare_origin'>('manual');
  let saving = $state(false);
  let errors = $state<string[]>([]);

  $effect(() => {
    if (!open) return;
    label = '';
    certificatePem = '';
    keyPem = '';
    provider = 'manual';
    saving = false;
    errors = [];
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    const errs: string[] = [];
    if (!label.trim()) errs.push(t('certs.auto.errLabel'));
    if (!certificatePem.includes('-----BEGIN CERTIFICATE-----')) {
      errs.push(t('certs.manual.errCertPem'));
    }
    if (!keyPem.includes('-----BEGIN') || !keyPem.includes('PRIVATE KEY-----')) {
      errs.push(t('certs.manual.errKeyPem'));
    }
    if (errs.length > 0) {
      errors = errs;
      return;
    }

    saving = true;
    errors = [];
    try {
      await api.importCertificate({
        label: label.trim(),
        certificate_pem: certificatePem.trim(),
        key_pem: keyPem.trim(),
        provider,
      });
      await onImported();
      onClose();
    } catch (err) {
      errors = [err instanceof Error ? err.message : t('certs.manual.errImport')];
    } finally {
      saving = false;
    }
  }
</script>

<ModalShell
  bind:open
  icon="shield"
  title={t('certs.manual.title')}
  description={t('certs.manual.desc')}
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  <form onsubmit={submit} class="space-y-4">
    <InlineError messages={errors} />

    <div class="grid gap-3 sm:grid-cols-2">
      <Field>
        <FieldLabel for="cert-label" class="block text-sm font-medium">{t('certs.manual.label')}</FieldLabel>
        <Input id="cert-label" bind:value={label} placeholder="app.example.com" class="gx-input mt-1" />
      </Field>
      <div>
        <label for="cert-provider" class="block text-sm font-medium">{t('certs.manual.source')}</label>
        <div class="mt-1">
          <SelectField
            id="cert-provider"
            value={provider}
            options={providerOptions}
            onChange={(next) => (provider = next as 'manual' | 'cloudflare_origin')}
          />
        </div>
      </div>
    </div>

    <Field>
      <FieldLabel for="cert-pem" class="block text-sm font-medium">{t('certs.manual.chain')}</FieldLabel>
      <Textarea
        id="cert-pem"
        bind:value={certificatePem}
        rows={5}
        placeholder="-----BEGIN CERTIFICATE-----"
        class="gx-input mt-1 min-h-28 p-3 font-mono text-xs"
      />
    </Field>

    <Field>
      <FieldLabel for="cert-key" class="block text-sm font-medium">{t('certs.manual.key')}</FieldLabel>
      <Textarea
        id="cert-key"
        bind:value={keyPem}
        rows={4}
        placeholder="-----BEGIN PRIVATE KEY-----"
        class="gx-input mt-1 min-h-24 p-3 font-mono text-xs"
      />
      <FieldDescription class="mt-1 text-xs text-text-muted">
        {t('certs.manual.hint')}
      </FieldDescription>
    </Field>

    <div class="gx-dialog-footer">
      <button type="button" onclick={onClose} class="gx-btn-outline">{t('common.cancel')}</button>
      <button type="submit" disabled={saving} class="gx-btn-primary">
        {saving ? t('certs.manual.submitting') : t('certs.manual.submit')}
      </button>
    </div>
  </form>
</ModalShell>
