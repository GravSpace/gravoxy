<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import * as api from '../api';
  import type { AppSettings, EnvPolicySummary, ThemePreference, UserRole } from '../types';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import SelectField from '../ui/SelectField.svelte';

  const themeOptions = [
    { value: 'system', label: 'Ikuti Sistem (System)' },
    { value: 'light', label: 'Terang (Light + Header Gelap)' },
    { value: 'dark', label: 'Gelap (Dark)' },
  ];

  const acmeDirOptions = [
    { value: 'production', label: 'Production' },
    { value: 'staging', label: 'Staging (Uji Coba)' },
  ];

  const unknownHostOptions = [
    { value: 'not_found', label: '404 Not Found' },
    { value: 'unavailable', label: '503 Service Unavailable' },
    { value: 'redirect', label: 'Redirect ke URL Default' },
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
  let notice = $state<string | null>(null);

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
    notice = null;
    try {
      const res = await api.updateSettings(settings);
      settings = res.settings;
      onThemeChange(settings.default_theme);
      notice = 'Pengaturan berhasil disimpan.';
    } catch (err) {
      error = err instanceof Error ? err.message : 'Gagal menyimpan pengaturan.';
    } finally {
      saving = false;
    }
  }
</script>

<section class="gx-enter space-y-6">
  <PageHeader
    title="Settings"
    subtitle="Preferensi ACME Let's Encrypt, perilaku host tidak dikenal, retensi log, dan tema tampilan."
  />

  <InlineError messages={error ? [error] : []} />

  {#if notice}
    <p role="status" class="gx-card border-status-success px-4 py-3 text-sm font-medium text-status-success">
      {notice}
    </p>
  {/if}

  <div class="grid gap-6 lg:grid-cols-3">
    <section class="gx-card p-6 lg:col-span-2">
      <div class="flex items-center gap-2 border-b border-hairline pb-4">
        <Icons name="settings" size={16} class="text-text-muted" />
        <h2 class="text-base font-semibold">Konfigurasi Aplikasi</h2>
      </div>

      {#if loading || !settings}
        <p class="mt-4 text-sm text-text-muted">Memuat pengaturan…</p>
      {:else}
        <form onsubmit={save} class="mt-5 space-y-5">
          <div class="grid gap-4 sm:grid-cols-2">
            <div>
              <label for="set-theme" class="block text-sm font-medium">Tema Peramban Ini</label>
              <div class="mt-1.5">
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
            <div>
              <label for="set-acme-dir" class="block text-sm font-medium">Direktori ACME Let's Encrypt</label>
              <div class="mt-1.5">
                <SelectField
                  id="set-acme-dir"
                  disabled={!canEdit}
                  bind:value={settings.acme_directory}
                  options={acmeDirOptions}
                />
              </div>
            </div>
          </div>

          <div class="grid gap-4 sm:grid-cols-2">
            <Field>
              <FieldLabel for="set-acme-email" class="block text-sm font-medium">Email Kontak ACME</FieldLabel>
              <Input
                id="set-acme-email"
                type="email"
                disabled={!canEdit}
                bind:value={settings.acme_email}
                placeholder="certs@company.com"
                class="gx-input mt-1.5 disabled:opacity-60"
              />
            </Field>
            <Field>
              <FieldLabel for="set-renew-days" class="block text-sm font-medium">Perpanjang Otomatis (Hari Sebelum Expired)</FieldLabel>
              <input
                id="set-renew-days"
                type="number"
                disabled={!canEdit}
                bind:value={settings.renew_days_before_expiry}
                class="gx-input mt-1.5 disabled:opacity-60"
              />
            </Field>
          </div>

          <div class="grid gap-4 sm:grid-cols-2">
            <div>
              <label for="set-unknown" class="block text-sm font-medium">Aksi Host Tidak Dikenal</label>
              <div class="mt-1.5">
                <SelectField
                  id="set-unknown"
                  disabled={!canEdit}
                  bind:value={settings.default_unknown_host}
                  options={unknownHostOptions}
                />
              </div>
            </div>
            <Field>
              <FieldLabel for="set-retention" class="block text-sm font-medium">Retensi Log (Hari)</FieldLabel>
              <input
                id="set-retention"
                type="number"
                disabled={!canEdit}
                bind:value={settings.log_retention_days}
                class="gx-input mt-1.5 disabled:opacity-60"
              />
            </Field>
          </div>

          {#if settings.default_unknown_host === 'redirect'}
            <Field>
              <FieldLabel for="set-redir-url" class="block text-sm font-medium">URL Redirect Default</FieldLabel>
              <Input
                id="set-redir-url"
                disabled={!canEdit}
                bind:value={settings.default_redirect_url}
                placeholder="https://example.com"
                class="gx-input mt-1.5 disabled:opacity-60"
              />
            </Field>
          {/if}

          <div class="gx-switch-group">
            <div class="gx-switch-row">
              <div>
                <p class="text-sm font-medium">Auto-Renew Aktif</p>
                <p class="text-xs text-text-muted">Perbarui sertifikat ACME otomatis sebelum kedaluwarsa</p>
              </div>
              <Switch
                disabled={!canEdit}
                checked={settings.auto_renew_enabled}
                onCheckedChange={(v) => {
                  if (settings) settings.auto_renew_enabled = v;
                }}
                aria-label="Auto-renew aktif"
              >
                <SwitchThumb />
              </Switch>
            </div>
            <div class="gx-switch-row">
              <div>
                <p class="text-sm font-medium">Access Log Proxy Aktif</p>
                <p class="text-xs text-text-muted">Catat permintaan trafik HTTP masuk sesuai retensi log</p>
              </div>
              <Switch
                disabled={!canEdit}
                checked={settings.access_log_enabled}
                onCheckedChange={(v) => {
                  if (settings) settings.access_log_enabled = v;
                }}
                aria-label="Access log aktif"
              >
                <SwitchThumb />
              </Switch>
            </div>
          </div>

          {#if canEdit}
            <div class="flex justify-end border-t border-hairline pt-4">
              <button type="submit" disabled={saving} class="gx-btn-primary">
                {saving ? 'Menyimpan…' : 'Simpan Pengaturan'}
              </button>
            </div>
          {:else}
            <FieldDescription class="text-xs text-text-muted">Hanya Admin yang dapat menyimpan pengaturan sistem.</FieldDescription>
          {/if}
        </form>
      {/if}
    </section>

    <section class="gx-card p-6">
      <div class="flex items-center gap-2 border-b border-hairline pb-4">
        <Icons name="security-safe" size={16} class="text-text-muted" />
        <h2 class="text-base font-semibold">Kebijakan Lingkungan</h2>
      </div>
      <p class="mt-3 text-xs leading-relaxed text-text-muted">
        Dikonfigurasi lewat environment variable saat proses berjalan dan terkunci (read-only) dari antarmuka web.
      </p>
      {#if envPolicy}
        <dl class="mt-4 divide-y divide-hairline text-sm">
          <div class="py-3">
            <dt class="text-xs font-medium text-text-muted">Listener Admin / Proxy</dt>
            <dd class="mt-1.5 flex flex-wrap items-center gap-1.5 font-mono text-xs text-text">
              <span class="gx-chip-mono">{envPolicy.admin_addr}</span>
              <span class="gx-chip-mono">{envPolicy.proxy_addr}</span>
            </dd>
          </div>
          <div class="py-3">
            <dt class="font-mono text-xs text-text-muted">GRAVOXY_UPSTREAM_NETWORKS</dt>
            <dd class="mt-1 font-mono text-xs leading-relaxed text-text break-all">
              {envPolicy.upstream_networks.length > 0 ? envPolicy.upstream_networks.join(', ') : '(kosong / tertutup)'}
            </dd>
          </div>
          <div class="py-3">
            <dt class="font-mono text-xs text-text-muted">GRAVOXY_UPSTREAM_PORTS</dt>
            <dd class="mt-1 font-mono text-xs leading-relaxed text-text">
              {envPolicy.upstream_ports.length > 0 ? envPolicy.upstream_ports.join(', ') : '(default)'}
            </dd>
          </div>
          <div class="py-3">
            <dt class="font-mono text-xs text-text-muted">GRAVOXY_STREAM_PORTS</dt>
            <dd class="mt-1 font-mono text-xs leading-relaxed text-text">
              {envPolicy.stream_ports.length > 0 ? envPolicy.stream_ports.join(', ') : '(nonaktif / tidak diizinkan)'}
            </dd>
          </div>
        </dl>
      {/if}
    </section>
  </div>
</section>
