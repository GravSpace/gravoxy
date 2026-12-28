<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import type { AppSettings, EnvPolicySummary, ThemePreference, UserRole } from '../types';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import SelectField from '../ui/SelectField.svelte';
  import EnvPolicyCard from './EnvPolicyCard.svelte';

  const themeOptions = [
    { value: 'system', label: 'Ikuti sistem' },
    { value: 'light', label: 'Terang (Light)' },
    { value: 'dark', label: 'Gelap (Dark)' },
  ];

  const acmeDirOptions = [
    { value: 'production', label: 'Production' },
    { value: 'staging', label: 'Staging (uji coba)' },
  ];

  const unknownHostOptions = [
    { value: 'not_found', label: '404 Not Found' },
    { value: 'unavailable', label: '503 Service Unavailable' },
    { value: 'redirect', label: 'Redirect ke URL default' },
  ];

  interface Props {
    role: UserRole;
    theme: ThemePreference;
    onThemeChange: (next: ThemePreference) => void;
  }

  let { role, theme, onThemeChange }: Props = $props();

  let settings = $state<AppSettings | null>(null);
  let envPolicy = $state<EnvPolicySummary | null>(null);
  let loading = $state(true);
  let saving = $state(false);
  let error = $state<string | null>(null);

  const canEdit = $derived(role === 'admin');

  async function load() {
    loading = true;
    error = null;
    try {
      const res = await api.getSettings();
      settings = res.settings;
      envPolicy = res.env_policy;
    } catch (err) {
      error = err instanceof Error ? err.message : 'Gagal memuat pengaturan.';
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void load();
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!settings || !canEdit) return;
    saving = true;
    error = null;
    try {
      const res = await api.updateSettings(settings);
      settings = res.settings;
      onThemeChange(settings.default_theme);
      toast.success('Pengaturan disimpan');
    } catch (err) {
      error = err instanceof Error ? err.message : 'Gagal menyimpan pengaturan.';
    } finally {
      saving = false;
    }
  }
</script>

<section class="gx-enter space-y-5">
  <PageHeader
    title="Settings"
    subtitle="Preferensi ACME Let's Encrypt, perilaku host tidak dikenal, analitik & privasi IP, serta kebijakan lingkungan."
  />

  <InlineError messages={error ? [error] : []} />

  {#if loading || !settings}
    <p class="text-sm text-text-muted" role="status">Memuat pengaturan…</p>
  {:else}
    <form onsubmit={save} class="gx-bento">
      <div class="gx-bento-span-8 grid grid-cols-1 gap-4">
        <section class="gx-bento-tile space-y-4">
          <div class="flex items-center gap-2 border-b border-hairline pb-3">
            <Icons name="monitor" size={16} class="text-accent" />
            <h2 class="text-base font-medium text-text">Tampilan & Tema</h2>
          </div>
          <div>
            <label for="set-theme" class="block text-sm font-medium">Tema default kontrol panel</label>
            <div class="mt-1.5 max-w-xs">
              <SelectField
                id="set-theme"
                value={theme}
                options={themeOptions}
                onChange={(next) => {
                  const val = next as ThemePreference;
                  onThemeChange(val);
                  if (settings) settings.default_theme = val;
                }}
              />
            </div>
          </div>
        </section>

        <section class="gx-bento-tile space-y-4">
          <div class="flex items-center gap-2 border-b border-hairline pb-3">
            <Icons name="shield" size={16} class="text-accent" />
            <h2 class="text-base font-medium text-text">ACME & Pembaruan Sertifikat</h2>
          </div>
          <div class="grid gap-4 sm:grid-cols-2">
            <div>
              <label for="set-acme-dir" class="block text-sm font-medium">Direktori ACME</label>
              <div class="mt-1.5">
                <SelectField id="set-acme-dir" disabled={!canEdit} bind:value={settings.acme_directory} options={acmeDirOptions} />
              </div>
            </div>
            <Field>
              <FieldLabel for="set-renew-days" class="block text-sm font-medium">Perpanjang sebelum (hari)</FieldLabel>
              <input id="set-renew-days" type="number" disabled={!canEdit} bind:value={settings.renew_days_before_expiry} class="gx-input mt-1.5 tabular-nums disabled:opacity-60" />
            </Field>
          </div>
          <Field>
            <FieldLabel for="set-acme-email" class="block text-sm font-medium">Email kontak ACME</FieldLabel>
            <Input id="set-acme-email" type="email" disabled={!canEdit} bind:value={settings.acme_email} placeholder="certs@example.com" class="gx-input mt-1.5 disabled:opacity-60" />
          </Field>
          <div class="gx-switch-row rounded-control border border-hairline bg-surface-inset px-3.5 py-2.5">
            <div>
              <p class="text-sm font-medium text-text">Auto-renew aktif</p>
              <p class="text-xs text-text-muted">Perbarui sertifikat ACME otomatis sebelum kedaluwarsa</p>
            </div>
            <Switch disabled={!canEdit} checked={settings.auto_renew_enabled} onCheckedChange={(v) => { if (settings) settings.auto_renew_enabled = v; }} aria-label="Auto-renew aktif">
              <SwitchThumb />
            </Switch>
          </div>
        </section>

        <section class="gx-bento-tile space-y-4">
          <div class="flex items-center gap-2 border-b border-hairline pb-3">
            <Icons name="activity" size={16} class="text-accent" />
            <h2 class="text-base font-medium text-text">Proxy, Analitik & Privasi IP</h2>
          </div>
          <div class="grid gap-4 sm:grid-cols-2">
            <div>
              <label for="set-unknown" class="block text-sm font-medium">Aksi host tidak dikenal</label>
              <div class="mt-1.5">
                <SelectField id="set-unknown" disabled={!canEdit} bind:value={settings.default_unknown_host} options={unknownHostOptions} />
              </div>
            </div>
            <Field>
              <FieldLabel for="set-retention" class="block text-sm font-medium">Retensi analitik (hari)</FieldLabel>
              <input id="set-retention" type="number" disabled={!canEdit} bind:value={settings.log_retention_days} class="gx-input mt-1.5 tabular-nums disabled:opacity-60" />
            </Field>
          </div>

          {#if settings.default_unknown_host === 'redirect'}
            <Field>
              <FieldLabel for="set-redir-url" class="block text-sm font-medium">URL redirect default</FieldLabel>
              <Input id="set-redir-url" disabled={!canEdit} bind:value={settings.default_redirect_url} placeholder="https://example.com" class="gx-input mt-1.5 disabled:opacity-60" />
            </Field>
          {/if}

          <div class="gx-switch-group">
            <div class="gx-switch-row">
              <div>
                <p class="text-sm font-medium text-text">Analitik & access log proxy aktif</p>
                <p class="text-xs text-text-muted">Catat statistik request secara non-blocking sesuai masa retensi</p>
              </div>
              <Switch disabled={!canEdit} checked={settings.access_log_enabled} onCheckedChange={(v) => { if (settings) settings.access_log_enabled = v; }} aria-label="Access log aktif">
                <SwitchThumb />
              </Switch>
            </div>
            <div class="gx-switch-row">
              <div>
                <p class="text-sm font-medium text-text">Anonimisasi IP klien</p>
                <p class="text-xs text-text-muted">Samarkan IP sebelum disimpan (/24 untuk IPv4, /48 untuk IPv6)</p>
              </div>
              <Switch disabled={!canEdit} checked={settings.anonymize_ip} onCheckedChange={(v) => { if (settings) settings.anonymize_ip = v; }} aria-label="Anonimisasi IP klien">
                <SwitchThumb />
              </Switch>
            </div>
          </div>

          {#if canEdit}
            <div class="flex justify-end border-t border-hairline pt-4">
              <button type="submit" disabled={saving} class="gx-btn-primary">
                {saving ? 'Menyimpan…' : 'Simpan pengaturan'}
              </button>
            </div>
          {:else}
            <FieldDescription class="text-xs text-text-muted">
              Hanya Admin yang dapat menyimpan pengaturan sistem.
            </FieldDescription>
          {/if}
        </section>
      </div>

      <div class="gx-bento-span-4 flex flex-col">
        <EnvPolicyCard {envPolicy} />
      </div>
    </form>
  {/if}
</section>
