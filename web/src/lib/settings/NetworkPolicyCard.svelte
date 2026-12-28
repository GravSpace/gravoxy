<script lang="ts">
  import { Button } from '@ui-sdk/svelte/button';
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import { t } from '../i18n/index.svelte';
  import type { EnvPolicySummary, NetworkPolicyInput } from '../types';
  import InlineError from '../ui/InlineError.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import AdminDomainFields from './AdminDomainFields.svelte';

  interface Props {
    envPolicy: EnvPolicySummary;
    canEdit: boolean;
    onUpdated: (next: EnvPolicySummary) => void;
  }

  let { envPolicy, canEdit, onUpdated }: Props = $props();

  let trustedProxies = $state('');
  let upstreamNetworks = $state('');
  let upstreamPorts = $state('');
  let streamPorts = $state('');
  let allowedOrigins = $state('');
  let allowAdminSelfProxy = $state(false);
  let saving = $state(false);
  let resetting = $state(false);
  let error = $state<string | null>(null);

  function syncFromSummary(summary: EnvPolicySummary) {
    trustedProxies = summary.trusted_proxies.join(', ');
    upstreamNetworks = summary.upstream_networks.join(', ');
    upstreamPorts = summary.upstream_ports.join(', ');
    streamPorts = summary.stream_ports.join(', ');
    allowedOrigins = summary.allowed_origins.join(', ');
    allowAdminSelfProxy = summary.allow_admin_self_proxy;
  }

  $effect(() => {
    syncFromSummary(envPolicy);
  });

  function splitList(raw: string): string[] {
    return raw.split(/[\n,]+/).map((item) => item.trim()).filter((item) => item.length > 0);
  }

  const dirty = $derived(
    trustedProxies !== envPolicy.trusted_proxies.join(', ') ||
      upstreamNetworks !== envPolicy.upstream_networks.join(', ') ||
      upstreamPorts !== envPolicy.upstream_ports.join(', ') ||
      streamPorts !== envPolicy.stream_ports.join(', ') ||
      allowedOrigins !== envPolicy.allowed_origins.join(', ') ||
      allowAdminSelfProxy !== envPolicy.allow_admin_self_proxy,
  );

  function listenerPortWarning(rawPorts: string): string | null {
    const adminPort = envPolicy.admin_addr.split(':').pop() ?? '';
    const proxyPort = envPolicy.proxy_addr.split(':').pop() ?? '';
    const proxyTlsPort = envPolicy.proxy_tls_addr?.split(':').pop() ?? '';
    const items = splitList(rawPorts);
    const hits: string[] = [];
    if (proxyPort && items.includes(proxyPort)) {
      hits.push(t('policy.warnProxyPort', { port: proxyPort, addr: envPolicy.proxy_addr }));
    }
    if (proxyTlsPort && envPolicy.proxy_tls_addr && items.includes(proxyTlsPort)) {
      hits.push(t('policy.warnProxyTlsPort', { port: proxyTlsPort, addr: envPolicy.proxy_tls_addr }));
    }
    if (adminPort && items.includes(adminPort) && !allowAdminSelfProxy) {
      hits.push(t('policy.warnAdminPort', { port: adminPort, addr: envPolicy.admin_addr }));
    }
    return hits.length > 0 ? hits.join('; ') + '.' : null;
  }

  const portWarning = $derived(listenerPortWarning(upstreamPorts));

  function parsePorts(raw: string): { ports: number[]; error: string | null } {
    const items = splitList(raw);
    const ports: number[] = [];
    for (const item of items) {
      if (!/^\d+$/.test(item)) return { ports: [], error: t('policy.errInvalidPort', { value: item }) };
      const n = Number(item);
      if (!Number.isInteger(n) || n < 1 || n > 65535) return { ports: [], error: t('policy.errPortRange', { value: item }) };
      ports.push(n);
    }
    return ports.length === 0 ? { ports: [], error: t('policy.errMinPort') } : { ports, error: null };
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!canEdit || saving || resetting) return;
    const networks = splitList(upstreamNetworks);
    if (networks.length === 0) {
      error = t('policy.errMinNetwork');
      return;
    }
    const parsedPorts = parsePorts(upstreamPorts);
    if (parsedPorts.error) {
      error = parsedPorts.error;
      return;
    }
    const payload: NetworkPolicyInput = {
      trusted_proxies: splitList(trustedProxies),
      upstream_networks: networks,
      upstream_ports: parsedPorts.ports,
      stream_ports: splitList(streamPorts),
      allowed_origins: splitList(allowedOrigins),
      allow_admin_self_proxy: allowAdminSelfProxy,
    };
    saving = true;
    error = null;
    try {
      const res = await api.updateNetworkPolicy(payload);
      onUpdated(res.env_policy);
      toast.success(t('policy.savedToast'));
    } catch (err) {
      const msg = err instanceof Error ? err.message : t('policy.saveError');
      error = msg;
      toast.error(msg);
    } finally {
      saving = false;
    }
  }

  async function resetToEnv() {
    if (!canEdit || saving || resetting || !envPolicy.policy_overridden) return;
    resetting = true;
    error = null;
    try {
      const res = await api.resetNetworkPolicy();
      onUpdated(res.env_policy);
      toast.success(t('policy.resetToast'));
    } catch (err) {
      const msg = err instanceof Error ? err.message : t('policy.resetError');
      error = msg;
      toast.error(msg);
    } finally {
      resetting = false;
    }
  }
</script>

<form onsubmit={save} class="gx-bento-tile space-y-5">
  <div class="flex flex-wrap items-start justify-between gap-2 border-b border-hairline pb-3">
    <div>
      <h2 class="text-[15px] font-medium text-text">{t('policy.title')}</h2>
      <p class="mt-0.5 text-xs text-text-muted">{t('policy.subtitle')}</p>
    </div>
    <StatusBadge
      tone={envPolicy.policy_overridden ? 'warning' : 'neutral'}
      label={envPolicy.policy_overridden ? t('env.overrideActive') : t('env.followingEnv')}
    />
  </div>

  <p class="gx-callout-note">{t('policy.guardrailNote')}</p>

  <InlineError messages={error ? [error] : []} />

  <div class="grid gap-4 sm:grid-cols-2">
    <Field>
      <div class="flex flex-wrap items-baseline justify-between gap-2">
        <FieldLabel for="pol-trusted" class="text-sm font-medium text-text">{t('policy.trustedLabel')}</FieldLabel>
        <code class="font-mono text-[11px] text-text-subtle">GRAVOXY_TRUSTED_PROXIES</code>
      </div>
      <textarea id="pol-trusted" rows="2" disabled={!canEdit} bind:value={trustedProxies} placeholder="127.0.0.1/32, 10.0.0.0/8" class="gx-input mt-1.5 min-h-[3.75rem] resize-y font-mono text-xs disabled:opacity-60"></textarea>
      <FieldDescription class="mt-1 text-xs text-text-muted">{t('policy.trustedDesc')}</FieldDescription>
    </Field>

    <Field>
      <div class="flex flex-wrap items-baseline justify-between gap-2">
        <FieldLabel for="pol-networks" class="text-sm font-medium text-text">{t('policy.networksLabel')}</FieldLabel>
        <code class="font-mono text-[11px] text-text-subtle">GRAVOXY_UPSTREAM_NETWORKS</code>
      </div>
      <textarea id="pol-networks" rows="2" disabled={!canEdit} bind:value={upstreamNetworks} placeholder="10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16" class="gx-input mt-1.5 min-h-[3.75rem] resize-y font-mono text-xs disabled:opacity-60"></textarea>
      <FieldDescription class="mt-1 text-xs text-text-muted">{t('policy.networksDesc')}</FieldDescription>
    </Field>

    <Field>
      <div class="flex flex-wrap items-baseline justify-between gap-2">
        <FieldLabel for="pol-ports" class="text-sm font-medium text-text">{t('policy.portsLabel')}</FieldLabel>
        <code class="font-mono text-[11px] text-text-subtle">GRAVOXY_UPSTREAM_PORTS</code>
      </div>
      <input id="pol-ports" type="text" disabled={!canEdit} bind:value={upstreamPorts} placeholder="80, 443, 3000, 8080, 8443" class="gx-input mt-1.5 font-mono text-xs tabular-nums disabled:opacity-60" />
      <FieldDescription class="mt-1 text-xs text-text-muted">{t('policy.portsDesc')}</FieldDescription>
    </Field>

    <Field>
      <div class="flex flex-wrap items-baseline justify-between gap-2">
        <FieldLabel for="pol-stream" class="text-sm font-medium text-text">{t('policy.streamLabel')}</FieldLabel>
        <code class="font-mono text-[11px] text-text-subtle">GRAVOXY_STREAM_PORTS</code>
      </div>
      <input id="pol-stream" type="text" disabled={!canEdit} bind:value={streamPorts} placeholder="5432, 3000-3010" class="gx-input mt-1.5 font-mono text-xs tabular-nums disabled:opacity-60" />
      <FieldDescription class="mt-1 text-xs text-text-muted">{t('policy.streamDesc')}</FieldDescription>
    </Field>
  </div>

  {#if portWarning}
    <p class="gx-callout-warning">{portWarning}</p>
  {/if}

  <AdminDomainFields
    bind:allowedOrigins
    bind:allowAdminSelfProxy
    adminAddr={envPolicy.admin_addr}
    proxyAddr={envPolicy.proxy_addr}
    upstreamPortsRaw={upstreamPorts}
    {canEdit}
  />

  {#if canEdit}
    <div class="flex flex-wrap items-center justify-between gap-2 border-t border-hairline pt-4">
      <Button type="button" onclick={resetToEnv} disabled={!envPolicy.policy_overridden || saving || resetting} class="gx-btn-outline">
        {resetting ? t('policy.resetting') : t('policy.resetBtn')}
      </Button>
      <div class="flex items-center gap-2">
        {#if dirty}
          <Button type="button" onclick={() => { syncFromSummary(envPolicy); error = null; }} disabled={saving || resetting} class="gx-btn-outline">
            {t('policy.cancelBtn')}
          </Button>
        {/if}
        <Button type="submit" disabled={!dirty || saving || resetting} class="gx-btn-primary">
          {saving ? t('policy.saving') : t('policy.saveBtn')}
        </Button>
      </div>
    </div>
  {:else}
    <FieldDescription class="border-t border-hairline pt-3 text-xs text-text-muted">{t('policy.adminOnly')}</FieldDescription>
  {/if}
</form>
