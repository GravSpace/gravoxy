<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import * as api from '../api';
  import type { CredentialView } from '../types';
  import InlineError from '../ui/InlineError.svelte';
  import ModalShell from '../ui/ModalShell.svelte';
  import SelectField from '../ui/SelectField.svelte';
  import { AUTOMATION_MODE_OPTIONS, ORIGIN_VALIDITY_OPTIONS } from './cert-options';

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
  const credOptions = $derived([
    { value: '', label: 'Pilih kredensial tersimpan…' },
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

    if (!label.trim()) errs.push('Label sertifikat wajib diisi.');
    if (domains.length === 0) errs.push('Minimal satu domain wajib diisi.');
    if (mode === 'letsencrypt_http01' && domains.some((d) => d.startsWith('*.'))) {
      errs.push("Wildcard (*.domain) tidak didukung oleh Let's Encrypt HTTP-01; gunakan Cloudflare DNS-01.");
    }
    if (mode !== 'letsencrypt_http01' && !credentialId) {
      errs.push('Pilih kredensial Cloudflare yang sesuai.');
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
      errors = [err instanceof Error ? err.message : 'Gagal menerbitkan sertifikat otomatis.'];
    } finally {
      saving = false;
    }
  }
</script>

<ModalShell
  bind:open
  icon="shield"
  title="Terbitkan Sertifikat Otomatis"
  description="Terbitkan sertifikat TLS melalui Let's Encrypt (HTTP-01 / DNS-01) atau Cloudflare Origin CA."
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  <form onsubmit={submit} class="space-y-4">
    <InlineError messages={errors} />

    {#if showDnsFallback}
      <div class="gx-inset flex flex-wrap items-center justify-between gap-3 p-3 text-xs text-text-muted">
        <p class="flex-1 leading-relaxed">
          Domain tampak dialihkan lewat HTTPS atau Cloudflare. Gunakan Cloudflare DNS-01 agar validasi berhasil tanpa mengekspos port 80/443 langsung.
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
          Ganti ke Cloudflare DNS-01
        </button>
      </div>
    {/if}

    <div>
      <label for="auto-mode" class="block text-sm font-medium">Metode Penerbitan</label>
      <div class="mt-1">
        <SelectField
          id="auto-mode"
          value={mode}
          options={AUTOMATION_MODE_OPTIONS}
          onChange={(next) => {
            mode = next as AutomationMode;
            credentialId = '';
          }}
        />
      </div>
    </div>

    <div class="gx-inset p-3 text-xs leading-relaxed text-text-muted">
      {#if mode === 'letsencrypt_http01'}
        Pastikan domain mengarah ke IP publik server ini dan port <span class="font-mono text-text">80</span> dapat mencapai listener proxy Gravoxy. Domain lokal (<span class="font-mono text-text">.local</span> / IP privat) akan ditolak oleh Let's Encrypt.
      {:else if mode === 'letsencrypt_dns_cf'}
        Gravoxy membuat record TXT <span class="font-mono text-text">_acme-challenge</span> otomatis lewat Cloudflare API dan menunggu propagasi DNS sebelum validasi.
      {:else}
        Memerlukan Cloudflare Origin CA Key (<span class="font-mono text-text">v1.0-...</span>). Sertifikat ini tepercaya oleh proxy Cloudflare (mode SSL Full Strict).
      {/if}
    </div>

    <Field>
      <FieldLabel for="auto-label" class="block text-sm font-medium">Label Sertifikat</FieldLabel>
      <Input id="auto-label" bind:value={label} placeholder="app.example.com" class="gx-input mt-1" />
    </Field>

    <Field>
      <FieldLabel for="auto-domains" class="block text-sm font-medium">Daftar Domain (pisahkan koma)</FieldLabel>
      <Input
        id="auto-domains"
        bind:value={domainsText}
        placeholder={mode === 'letsencrypt_http01' ? 'app.example.com' : 'example.com, *.example.com'}
        class="gx-input mt-1 font-mono"
      />
      <FieldDescription class="mt-1 text-xs text-text-muted">
        {#if mode === 'letsencrypt_http01'}
          Hanya hostname publik valid (non-wildcard).
        {:else}
          Mendukung domain apex maupun wildcard (<span class="font-mono">*.example.com</span>).
        {/if}
      </FieldDescription>
    </Field>

    {#if mode !== 'letsencrypt_http01'}
      <div>
        <label for="auto-cred" class="block text-sm font-medium">Kredensial Cloudflare</label>
        <div class="mt-1">
          <SelectField id="auto-cred" bind:value={credentialId} options={credOptions} />
        </div>
      </div>
    {/if}

    {#if mode === 'cloudflare_origin'}
      <div>
        <label for="origin-days" class="block text-sm font-medium">Masa Berlaku (Hari)</label>
        <div class="mt-1">
          <SelectField
            id="origin-days"
            value={String(validityDays)}
            options={ORIGIN_VALIDITY_OPTIONS}
            onChange={(next) => (validityDays = Number(next))}
          />
        </div>
      </div>
    {:else}
      <div class="gx-switch-group">
        <div class="gx-switch-row">
          <div>
            <p class="text-sm font-medium">Perpanjangan Otomatis (Auto-Renew)</p>
            <p class="text-xs text-text-muted">Perbarui otomatis sebelum masa berlaku berakhir</p>
          </div>
          <Switch checked={autoRenew} onCheckedChange={(v) => (autoRenew = v)} aria-label="Perpanjangan otomatis">
            <SwitchThumb />
          </Switch>
        </div>
      </div>
    {/if}

    <div class="gx-dialog-footer">
      <button type="button" onclick={onClose} class="gx-btn-outline">Batal</button>
      <button type="submit" disabled={saving} class="gx-btn-primary">
        {saving ? 'Memproses ACME / API…' : 'Terbitkan Sertifikat'}
      </button>
    </div>
  </form>
</ModalShell>
