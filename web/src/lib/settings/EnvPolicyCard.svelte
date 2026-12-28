<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { EnvPolicySummary } from '../types';
  import Icons from '../ui/Icons.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';

  interface Props {
    envPolicy: EnvPolicySummary;
    onOpenNetwork?: () => void;
  }

  let { envPolicy, onOpenNetwork }: Props = $props();

  const isInsecureRemoteHttp = $derived.by(() => {
    if (typeof window === 'undefined') return false;
    const host = window.location.hostname;
    const local = host === 'localhost' || host === '127.0.0.1' || host === '::1' || host === '[::1]';
    return window.location.protocol === 'http:' && !local;
  });
</script>

<div class="gx-bento" aria-label={t('env.title')}>
  <section class="gx-bento-tile gx-bento-tile-compact gx-bento-span-5 justify-between gap-2.5">
    <div class="flex items-center justify-between gap-2">
      <h2 class="text-xs font-medium text-text-muted">{t('env.listeners')}</h2>
      {#if isInsecureRemoteHttp}
        <span class="inline-flex items-center gap-1 text-[11px] text-status-warning" title={t('env.httpAdminHint')}>
          <Icons name="warning" size={13} />
          <span>HTTP</span>
        </span>
      {/if}
    </div>
    <div class="flex flex-wrap items-center gap-1.5 font-mono text-xs text-text">
      <span class="gx-chip-mono">{envPolicy.admin_addr}</span>
      <span class="gx-chip-mono">{envPolicy.proxy_addr}</span>
      {#if envPolicy.proxy_tls_addr}
        <span class="gx-chip-mono">{envPolicy.proxy_tls_addr}</span>
      {/if}
    </div>
  </section>

  <section class="gx-bento-tile gx-bento-tile-compact gx-bento-span-4 justify-between gap-2.5">
    <h2 class="text-xs font-medium text-text-muted">{t('env.geoip')}</h2>
    <div class="flex flex-wrap items-center gap-1.5">
      <StatusBadge tone={envPolicy.geo_city_loaded ? 'success' : 'neutral'} label={envPolicy.geo_city_loaded ? t('env.cityActive') : t('env.cityMissing')} />
      <StatusBadge tone={envPolicy.geo_asn_loaded ? 'success' : 'neutral'} label={envPolicy.geo_asn_loaded ? t('env.asnActive') : t('env.asnMissing')} />
    </div>
    <p class="text-[11px] text-text-subtle">{t('env.geoipDesc')}</p>
  </section>

  <section class="gx-bento-tile gx-bento-tile-compact gx-bento-span-3 justify-between gap-2.5">
    <div class="flex items-center justify-between gap-2">
      <h2 class="text-xs font-medium text-text-muted">{t('env.policySource')}</h2>
      {#if onOpenNetwork}
        <button type="button" onclick={onOpenNetwork} class="text-xs font-medium text-accent hover:underline">
          {t('env.manageNetwork')}
        </button>
      {/if}
    </div>
    <div class="flex flex-wrap items-center gap-1.5">
      <StatusBadge
        tone={envPolicy.policy_overridden ? 'warning' : 'neutral'}
        label={envPolicy.policy_overridden ? t('env.overrideActive') : t('env.followingEnv')}
      />
      {#if envPolicy.allow_admin_self_proxy}
        <StatusBadge tone="warning" label={t('env.selfProxyActive')} />
      {/if}
    </div>
  </section>
</div>
