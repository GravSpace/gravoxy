<script lang="ts">
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import { t } from '../i18n/index.svelte';
  import type { CertificateView, CredentialView, UserRole } from '../types';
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
  const acmeCount = $derived(
    activeCerts.filter((c) => c.provider.startsWith('letsencrypt')).length,
  );
  const originCaCount = $derived(
    activeCerts.filter((c) => c.provider === 'cloudflare_origin').length,
  );
  const manualCount = $derived(
    Math.max(0, activeCerts.length - acmeCount - originCaCount),
  );
  const certTotal = $derived(Math.max(1, activeCerts.length));

  async function load() {
    loading = true;
    error = null;
    try {
      const [cRes, crRes] = await Promise.all([api.listCertificates(), api.listCredentials()]);
      certs = cRes.certificates;
      credentials = crRes.credentials;
    } catch (err) {
      const msg = err instanceof Error ? err.message : t('certs.loadError');
      error = msg;
      toast.error(msg);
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
      toast.success(t('certs.revokedToast'), { description: label });
    } catch (err) {
      toast.error(err instanceof Error ? err.message : t('certs.revokeError'));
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
    title={t('certs.title')}
    subtitle={t('certs.subtitle')}
  >
    {#snippet actions()}
      {#if !readOnly}
        <button type="button" onclick={() => (credsOpen = true)} class="gx-btn-outline">
          <Icons name="key" size={16} />
          <span>{t('certs.cfCredsBtn', { count: credentials.length })}</span>
        </button>
        <button type="button" onclick={() => (manualOpen = true)} class="gx-btn-outline">
          <span>{t('certs.importManual')}</span>
        </button>
        <button type="button" onclick={() => (autoOpen = true)} class="gx-btn-primary">
          <Icons name="plus" size={16} />
          <span>{t('certs.issueAuto')}</span>
        </button>
      {/if}
    {/snippet}
  </PageHeader>

  <InlineError messages={error ? [error] : []} />

  <div class="gx-bento">
    <section class="gx-bento-tile gx-bento-tile-flush gx-bento-span-8 justify-between">
      <div class="gx-bento-header px-5 py-4">
        <div>
          <h2 class="text-sm font-medium text-text">{t('certs.distTitle')}</h2>
          <p class="mt-0.5 text-xs text-text-muted">{t('certs.distSub', { revoked: certs.length - activeCerts.length, autoRenew: autoRenewCount })}</p>
        </div>
        <span class="font-mono text-xs tabular-nums text-text-subtle">{t('certs.activeCount', { count: activeCerts.length })}</span>
      </div>
      <div class="gx-metric-strip">
        <div class="gx-metric-cell">
          <span class="text-xs text-text-muted">Let's Encrypt</span>
          <span class="mt-2 text-2xl font-medium leading-none tabular-nums text-text">{acmeCount}</span>
        </div>
        <div class="gx-metric-cell">
          <span class="text-xs text-text-muted">Origin CA</span>
          <span class="mt-2 text-2xl font-medium leading-none tabular-nums text-text">{originCaCount}</span>
        </div>
        <div class="gx-metric-cell">
          <span class="text-xs text-text-muted">Manual PEM</span>
          <span class="mt-2 text-2xl font-medium leading-none tabular-nums text-text">{manualCount}</span>
        </div>
      </div>
      <div class="border-t border-hairline px-5 py-3">
        <div class="flex h-1.5 w-full gap-1 overflow-hidden rounded-full bg-surface-inset">
          {#if activeCerts.length > 0}
            {#if acmeCount > 0}
              <div class="h-full rounded-full bg-accent" style="width: {Math.max(4, Math.round((acmeCount / certTotal) * 100))}%"></div>
            {/if}
            {#if originCaCount > 0}
              <div class="h-full rounded-full bg-text-muted" style="width: {Math.max(4, Math.round((originCaCount / certTotal) * 100))}%"></div>
            {/if}
            {#if manualCount > 0}
              <div class="h-full rounded-full bg-border" style="width: {Math.max(4, Math.round((manualCount / certTotal) * 100))}%"></div>
            {/if}
          {/if}
        </div>
      </div>
    </section>

    <section class="gx-bento-tile gx-bento-span-4 justify-between gap-4">
      <span class="text-sm font-medium text-text">{t('certs.expiringSoon')}</span>
      <p class="text-[1.75rem] font-medium leading-none tabular-nums tracking-[-0.025em] {expiringSoonCount > 0 ? 'text-status-warning' : 'text-text'}">
        {expiringSoonCount}
      </p>
      <div class="flex items-center justify-between gap-2 border-t border-hairline pt-3 text-xs text-text-muted">
        <span class="tabular-nums">{t('certs.cfCredCount', { count: credentials.length })}</span>
        {#if !readOnly}
          <button type="button" onclick={() => (credsOpen = true)} class="cursor-pointer font-medium text-accent hover:underline">
            {t('certs.manage')}
          </button>
        {/if}
      </div>
    </section>
  </div>

  <section class="gx-card overflow-hidden">
    <div class="flex items-center justify-between gap-3 border-b border-hairline px-5 py-3.5">
      <h2 class="text-sm font-medium text-text">{t('certs.storedTitle')}</h2>
      <span class="font-mono text-xs tabular-nums text-text-subtle">{t('certs.certCount', { count: certs.length })}</span>
    </div>

    {#if loading}
      <p class="p-5 text-sm text-text-muted">{t('certs.loading')}</p>
    {:else if certs.length === 0}
      <EmptyState
        icon="shield"
        title={t('certs.emptyTitle')}
        description={t('certs.emptyDesc')}
        actionLabel={readOnly ? undefined : t('certs.issueAuto')}
        onAction={readOnly ? undefined : () => (autoOpen = true)}
      />
    {:else}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div role="region" aria-label={t('certs.tableAria')} tabindex="0" class="gx-table-wrap">
        <table class="w-full border-collapse text-left text-sm">
          <thead>
            <tr>
              <th scope="col" class="gx-th">{t('certs.colLabel')}</th>
              <th scope="col" class="gx-th">{t('certs.colProvider')}</th>
              <th scope="col" class="gx-th">{t('certs.colExpiry')}</th>
              <th scope="col" class="gx-th">{t('certs.colStatus')}</th>
              <th scope="col" class="gx-th text-right">{t('certs.colActions')}</th>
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
                    <p class="mt-0.5 text-xs text-status-success">{t('certs.autoRenewActive')}</p>
                  {/if}
                </td>
                <td class="gx-td font-mono text-xs tabular-nums whitespace-nowrap text-text-muted">
                  {cert.not_after.slice(0, 10)}
                </td>
                <td class="gx-td">
                  <StatusBadge
                    tone={cert.revoked ? 'danger' : 'success'}
                    label={cert.revoked ? t('certs.revoked') : t('common.active')}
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
                      {t('certs.revoke')}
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
  title={t('certs.revokeTitle')}
  body={revokeTarget ? t('certs.revokeBody', { label: revokeTarget.label }) : ''}
  confirmLabel={t('certs.revokeConfirm')}
  danger
  onConfirm={confirmRevoke}
  onCancel={() => (revokeTarget = null)}
/>
