<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { Textarea } from '@ui-sdk/svelte/textarea';
  import * as api from '../api';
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
    if (!label.trim()) errs.push('Label sertifikat wajib diisi.');
    if (!certificatePem.includes('-----BEGIN CERTIFICATE-----')) {
      errs.push('Certificate PEM harus memuat blok PEM sertifikat yang valid.');
    }
    if (!keyPem.includes('-----BEGIN') || !keyPem.includes('PRIVATE KEY-----')) {
      errs.push('Private Key PEM harus memuat blok PEM private key yang valid.');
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
      errors = [err instanceof Error ? err.message : 'Gagal mengimpor sertifikat.'];
    } finally {
      saving = false;
    }
  }
</script>

<ModalShell
  bind:open
  icon="shield"
  title="Impor Sertifikat Manual / Cloudflare Origin PEM"
  description="Private key disimpan terpisah di direktori rahasia dengan izin 0600 dan tidak pernah dikirim ulang ke browser."
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  <form onsubmit={submit} class="space-y-4">
    <InlineError messages={errors} />

    <div class="grid gap-3 sm:grid-cols-2">
      <Field>
        <FieldLabel for="cert-label" class="block text-sm font-medium">Label Sertifikat</FieldLabel>
        <Input id="cert-label" bind:value={label} placeholder="app.example.com" class="gx-input mt-1" />
      </Field>
      <div>
        <label for="cert-provider" class="block text-sm font-medium">Sumber / Tipe</label>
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
      <FieldLabel for="cert-pem" class="block text-sm font-medium">Certificate Chain PEM</FieldLabel>
      <Textarea
        id="cert-pem"
        bind:value={certificatePem}
        rows={5}
        placeholder="-----BEGIN CERTIFICATE-----"
        class="gx-input mt-1 min-h-28 p-3 font-mono text-xs"
      />
    </Field>

    <Field>
      <FieldLabel for="cert-key" class="block text-sm font-medium">Private Key PEM (PKCS#8)</FieldLabel>
      <Textarea
        id="cert-key"
        bind:value={keyPem}
        rows={4}
        placeholder="-----BEGIN PRIVATE KEY-----"
        class="gx-input mt-1 min-h-24 p-3 font-mono text-xs"
      />
      <FieldDescription class="mt-1 text-xs text-text-muted">
        Pastikan sertifikat berstatus valid dan sesuai hostname target.
      </FieldDescription>
    </Field>

    <div class="gx-dialog-footer">
      <button type="button" onclick={onClose} class="gx-btn-outline">Batal</button>
      <button type="submit" disabled={saving} class="gx-btn-primary">
        {saving ? 'Mengimpor…' : 'Impor Sertifikat'}
      </button>
    </div>
  </form>
</ModalShell>
