<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import { t } from '../i18n/index.svelte';

  interface Props {
    allowedOrigins: string;
    allowAdminSelfProxy: boolean;
    adminAddr: string;
    proxyAddr: string;
    upstreamPortsRaw: string;
    canEdit: boolean;
  }

  let {
    allowedOrigins = $bindable(),
    allowAdminSelfProxy = $bindable(),
    adminAddr,
    proxyAddr,
    upstreamPortsRaw,
    canEdit,
  }: Props = $props();

  const adminPort = $derived(adminAddr.split(':').pop() ?? '');
  const hasAdminPort = $derived(
    adminPort.length > 0 &&
      upstreamPortsRaw
        .split(/[\n,]+/)
        .map((s) => s.trim())
        .includes(adminPort),
  );

  const currentOrigin = $derived(typeof window !== 'undefined' ? window.location.origin : '');

  const currentOriginPresent = $derived.by(() => {
    if (!currentOrigin) return true;
    const list = allowedOrigins
      .split(/[\n,]+/)
      .map((s) => s.trim().replace(/\/+$/, '').toLowerCase())
      .filter(Boolean);
    return list.length === 0 || list.includes(currentOrigin.toLowerCase());
  });

  const isInsecureRemoteHttp = $derived.by(() => {
    if (typeof window === 'undefined') return false;
    const host = window.location.hostname;
    const local = host === 'localhost' || host === '127.0.0.1' || host === '::1' || host === '[::1]';
    return window.location.protocol === 'http:' && !local;
  });
</script>

<div class="space-y-4 border-t border-hairline pt-4">
  <div>
    <h3 class="text-sm font-medium text-text">{t('domain.title')}</h3>
    <p class="mt-0.5 text-xs text-text-muted">{t('domain.desc')}</p>
  </div>

  {#if isInsecureRemoteHttp}
    <p class="gx-callout-warning">
      {t('domain.insecureHttpWarn', { origin: currentOrigin })}
    </p>
  {/if}

  <Field>
    <div class="flex flex-wrap items-baseline justify-between gap-2">
      <FieldLabel for="pol-origins" class="text-sm font-medium text-text">
        {t('domain.originsLabel')}
      </FieldLabel>
      <code class="font-mono text-[11px] text-text-subtle">GRAVOXY_ALLOWED_ORIGINS</code>
    </div>
    <textarea
      id="pol-origins"
      rows="2"
      disabled={!canEdit}
      bind:value={allowedOrigins}
      placeholder="https://proxy.example.com, http://localhost:8787"
      class="gx-input mt-1.5 min-h-[3.75rem] resize-y font-mono text-xs disabled:opacity-60"
    ></textarea>
    <FieldDescription class="mt-1 text-xs text-text-muted">
      {t('domain.originsDesc')}
    </FieldDescription>
  </Field>

  {#if !currentOriginPresent}
    <p class="gx-callout-warning">{t('domain.missingOriginWarn')}</p>
  {/if}

  <div class="gx-switch-group">
    <div class="gx-switch-row">
      <div>
        <p class="text-sm font-medium text-text">{t('domain.selfProxyTitle')}</p>
        <p class="text-xs text-text-muted">
          {t('domain.selfProxyDesc', { adminAddr, proxyAddr })}
        </p>
      </div>
      <Switch
        checked={allowAdminSelfProxy}
        disabled={!canEdit}
        onCheckedChange={(v) => (allowAdminSelfProxy = v)}
        aria-label={t('domain.selfProxyTitle')}
      >
        <SwitchThumb />
      </Switch>
    </div>
  </div>

  {#if allowAdminSelfProxy}
    <p class="gx-callout-warning">
      {t('domain.selfProxyWarn')}
      {#if !hasAdminPort && adminPort}
        {t('domain.addAdminPortHint', { port: adminPort })}
      {/if}
    </p>
  {/if}
</div>
