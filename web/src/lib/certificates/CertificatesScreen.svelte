<script lang="ts">
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import type { CertificateView, CredentialView, UserRole } from '../types';
  import BentoStatTile from '../ui/BentoStatTile.svelte';
  import ConfirmAlert from '../ui/ConfirmAlert.svelte';
  import EmptyState from '../ui/EmptyState.svelte';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import AutomationCertModal from './AutomationCertModal.svelte';
  import CredentialsModal from './CredentialsModal.svelte';
  import ManualCertModal from './ManualCertModal.svelte';

  interface Props {
    role: UserRole;
  }

  let { role }: Props = $props();

  let certs = $state<CertificateView[]>([]);
  let credentials = $state<CredentialView[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);

  let manualOpen = $state(false);
  let autoOpen = $state(false);
  let credsOpen = $state(false);
  let revokeTarget = $state<CertificateView | null>(null);

  const readOnly = $derived(role === 'viewer');
  const activeCerts = $derived(certs.filter((c) => !c.revoked));
  const autoRenewCount = $derived(activeCerts.filter((c) => c.auto_renew).length);
  const expiringSoonCount = $derived(
    activeCerts.filter((c) => Date.parse(c.not_after) - Date.now() <= 30 * 86_400_000).length,
  );

  async function load() {
    loading = true;
    error = null;
    try {
      const [cRes, crRes] = await Promise.all([api.listCertificates(), api.listCredentials()]);
      certs = cRes.certificates;
      credentials = crRes.credentials;
    } catch (err) {
      error = err instanceof Error ? err.message : 'Gagal memuat daftar sertifikat.';
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void load();
  });

  async function confirmRevoke() {
    if (!revokeTarget) return;
    const label = revokeTarget.label;
    try {
      await api.revokeCertificate(revokeTarget.id);
      revokeTarget = null;
      await load();
      toast.success('Sertifikat dicabut', { description: label });
    } catch (err) {
      error = err instanceof Error ? err.message : 'Gagal mencabut sertifikat.';
      revokeTarget = null;
    }
  }

  function providerLabel(p: string): string {
    if (p === 'letsencrypt_http01' || p === 'letsencrypt_http') return "Let's Encrypt HTTP-01";
    if (p === 'letsencrypt_dns_cf' || p === 'letsencrypt_dns_cloudflare') {
      return "Let's Encrypt Cloudflare DNS-01";
    }
    if (p === 'cloudflare_origin') return 'Cloudflare Origin CA';
    return 'Manual PEM';
  }
</script>

<section class="gx-enter space-y-6">
  <PageHeader
    title="Certificates"
    subtitle="Kelola sertifikat Manual PEM, Auto Let's Encrypt (HTTP-01 & DNS-01), dan Cloudflare Origin CA."
  >
    {#snippet actions()}
      {#if !readOnly}
        <button type="button" onclick={() => (credsOpen = true)} class="gx-btn-outline">
          <Icons name="key" size={16} />
          <span>Kredensial Cloudflare ({credentials.length})</span>
        </button>
        <button type="button" onclick={() => (manualOpen = true)} class="gx-btn-outline">
          <span>Impor manual</span>
        </button>
        <button type="button" onclick={() => (autoOpen = true)} class="gx-btn-primary">
          <Icons name="plus" size={16} />
          <span>Terbitkan otomatis</span>
        </button>
      {/if}
    {/snippet}
  </PageHeader>

  <InlineError messages={error ? [error] : []} />

  <div class="gx-bento">
    <BentoStatTile label="Sertifikat aktif" value={activeCerts.length} meta="{certs.length - activeCerts.length} dicabut" icon="shield" tone="accent" />
    <BentoStatTile label="Kedaluwarsa < 30h" value={expiringSoonCount} meta="Perlu pemantauan" icon="activity" tone={expiringSoonCount > 0 ? 'warning' : 'success'} />
    <BentoStatTile label="Auto-renew" value={autoRenewCount} meta="ACME otomatis" icon="refresh" />
    <BentoStatTile label="Kredensial DNS" value={credentials.length} meta="Cloudflare token/key" icon="key" onclick={readOnly ? undefined : () => (credsOpen = true)} />
  </div>

  <section class="gx-card overflow-hidden">
    <div class="flex items-center justify-between gap-3 border-b border-hairline px-5 py-4">
      <div class="flex items-center gap-2">
        <Icons name="shield" size={16} class="text-accent" />
        <h2 class="text-base font-medium text-text">Sertifikat Tersimpan</h2>
      </div>
      <span class="gx-chip-mono tabular-nums">{certs.length} sertifikat</span>
    </div>

    {#if loading}
      <p class="p-5 text-sm text-text-muted">Memuat sertifikat…</p>
    {:else if certs.length === 0}
      <EmptyState
        icon="shield"
        title="Belum ada sertifikat TLS"
        description="Terbitkan sertifikat otomatis via Let's Encrypt HTTP-01 / Cloudflare DNS-01, Cloudflare Origin CA, atau impor PEM manual."
      />
    {:else}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div role="region" aria-label="Tabel sertifikat TLS" tabindex="0" class="gx-table-wrap">
        <table class="w-full border-collapse text-left text-sm">
          <thead>
            <tr>
              <th scope="col" class="gx-th">Label & SAN</th>
              <th scope="col" class="gx-th">Penyedia</th>
              <th scope="col" class="gx-th">Berlaku hingga</th>
              <th scope="col" class="gx-th">Status</th>
              <th scope="col" class="gx-th text-right">Aksi</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-hairline">
            {#each certs as cert (cert.id)}
              <tr class="transition-colors hover:bg-surface">
                <td class="gx-td">
                  <p class="font-medium text-text">{cert.label}</p>
                  <p class="mt-0.5 font-mono text-xs break-all text-text-muted">{cert.dns_names.join(', ')}</p>
                  {#if cert.last_error}
                    <p class="mt-1 text-xs text-status-danger">{cert.last_error}</p>
                  {/if}
                </td>
                <td class="gx-td text-text-muted">
                  <p>{providerLabel(cert.provider)}</p>
                  {#if cert.auto_renew}
                    <p class="mt-0.5 text-xs text-status-success">Auto-renew aktif</p>
                  {/if}
                </td>
                <td class="gx-td font-mono text-xs tabular-nums whitespace-nowrap text-text-muted">
                  {cert.not_after.slice(0, 10)}
                </td>
                <td class="gx-td">
                  <StatusBadge
                    tone={cert.revoked ? 'danger' : 'success'}
                    label={cert.revoked ? 'Dicabut' : 'Aktif'}
                    detail={cert.fingerprint_sha256}
                  />
                </td>
                <td class="gx-td text-right">
                  {#if !readOnly && !cert.revoked}
                    <button
                      type="button"
                      onclick={() => (revokeTarget = cert)}
                      class="gx-btn-ghost-danger"
                    >
                      Cabut
                    </button>
                  {:else}
                    <span class="text-xs text-text-muted">—</span>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>
</section>

<ManualCertModal bind:open={manualOpen} onImported={load} onClose={() => (manualOpen = false)} />
<AutomationCertModal bind:open={autoOpen} {credentials} onIssued={load} onClose={() => (autoOpen = false)} />
<CredentialsModal bind:open={credsOpen} {credentials} onChanged={load} onClose={() => (credsOpen = false)} />

<ConfirmAlert
  open={revokeTarget !== null}
  title="Cabut Sertifikat TLS?"
  body={revokeTarget ? `Sertifikat "${revokeTarget.label}" tidak dapat dipakai oleh aktivasi revisi baru setelah dicabut.` : ''}
  confirmLabel="Cabut sertifikat"
  danger
  onConfirm={confirmRevoke}
  onCancel={() => (revokeTarget = null)}
/>
