<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { PasswordInput, PasswordInputControl, PasswordInputToggle } from '@ui-sdk/svelte/password-input';
  import * as api from '../api';
  import type { CredentialProvider, CredentialView } from '../types';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import ModalShell from '../ui/ModalShell.svelte';
  import SelectField from '../ui/SelectField.svelte';

  const providerOptions = [
    {
      value: 'cloudflare_dns_token',
      label: 'Cloudflare DNS API Token',
      description: 'Untuk tantangan ACME DNS-01 (izin Zone:DNS:Edit)',
    },
    {
      value: 'cloudflare_origin_key',
      label: 'Cloudflare Origin CA Key',
      description: 'Untuk menerbitkan sertifikat Origin CA 15 tahun',
    },
  ];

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
    if (!label.trim()) errs.push('Label kredensial wajib diisi.');
    if (secret.trim().length < 8) errs.push('Token atau Origin CA Key tampak terlalu pendek.');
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
      errors = [err instanceof Error ? err.message : 'Gagal menyimpan kredensial.'];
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
      errors = [err instanceof Error ? err.message : 'Gagal menghapus kredensial.'];
    } finally {
      busy = false;
    }
  }
</script>

<ModalShell
  bind:open
  icon="key"
  title="Kredensial Cloudflare (DNS Token & Origin Key)"
  description="Rahasia disimpan di direktori terlindungi server (mode 0600) dan tidak pernah ditampilkan kembali."
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  <div class="space-y-5">
    <InlineError messages={errors} />

    {#if credentials.length > 0}
      <div class="space-y-2">
        <p class="text-sm font-medium">Kredensial Tersimpan</p>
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
                class="gx-btn-outline text-status-danger"
              >
                Hapus
              </button>
            </li>
          {/each}
        </ul>
      </div>
    {/if}

    <form onsubmit={addCredential} class="space-y-4">
      <div class="flex items-center justify-between gap-2 border-b border-hairline pb-2">
        <p class="text-sm font-semibold">Tambah Kredensial Baru</p>
      </div>

      <div class="grid gap-3 sm:grid-cols-2">
        <div>
          <label for="cred-provider" class="block text-sm font-medium">Tipe Kredensial</label>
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
          <FieldLabel for="cred-label" class="block text-sm font-medium">Label</FieldLabel>
          <Input id="cred-label" bind:value={label} placeholder="CF Zone DNS Edit" class="gx-input mt-1" />
        </Field>
      </div>

      <Field>
        <FieldLabel for="cred-secret" class="block text-sm font-medium">API Token / Origin CA Key</FieldLabel>
        <PasswordInput bind:value={secret} class="mt-1 flex items-center gap-2">
          <PasswordInputControl
            id="cred-secret"
            placeholder="v1.0-..."
            class="gx-input flex-1 font-mono"
          />
          <PasswordInputToggle
            aria-label="Lihat atau sembunyikan rahasia"
            class="gx-btn-outline min-w-11 px-2.5"
          >
            {#snippet children(state)}
              <Icons name={state.visible ? 'eye-off' : 'eye'} size={16} />
            {/snippet}
          </PasswordInputToggle>
        </PasswordInput>
      </Field>

      <Field>
        <FieldLabel for="cred-zone" class="block text-sm font-medium">Petunjuk Zone (Opsional)</FieldLabel>
        <Input id="cred-zone" bind:value={zoneHint} placeholder="example.com" class="gx-input mt-1" />
        <FieldDescription class="mt-1 text-xs text-text-muted">
          Untuk DNS-01 gunakan scoped API Token dengan izin Zone:DNS:Edit.
        </FieldDescription>
      </Field>

      <div class="gx-dialog-footer">
        <button type="button" onclick={onClose} class="gx-btn-outline">Tutup</button>
        <button type="submit" disabled={busy} class="gx-btn-primary">
          {busy ? 'Menyimpan…' : 'Simpan Kredensial'}
        </button>
      </div>
    </form>
  </div>
</ModalShell>
