<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { HostView, StreamView } from '../types';
  import EmptyState from '../ui/EmptyState.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import { describeTarget, hostModeLabel } from './host-diff';

  interface Props {
    loading: boolean;
    hosts: HostView[];
    streams: StreamView[];
    tab: string;
  }

  let { loading, hosts, streams, tab }: Props = $props();
</script>

{#if loading}
  <p class="p-5 text-sm text-text-muted" role="status">{t('hosts.servingSection.loading')}</p>
{:else if tab === 'streams'}
  {#if streams.length === 0}
    <EmptyState
      compact
      icon="global"
      title={t('hosts.servingSection.emptyStreamsTitle')}
      description={t('hosts.servingSection.emptyStreamsDesc')}
    />
  {:else}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div role="region" aria-label={t('hosts.servingSection.streamsTableAria')} tabindex="0" class="gx-table-wrap">
      <table class="w-full border-collapse text-left text-sm">
        <thead>
          <tr>
            <th scope="col" class="gx-th">{t('hosts.servingSection.colPublicPort')}</th>
            <th scope="col" class="gx-th">{t('hosts.servingSection.colTarget')}</th>
            <th scope="col" class="gx-th">{t('hosts.servingSection.colProtocol')}</th>
          </tr>
        </thead>
        <tbody class="divide-y divide-hairline">
          {#each streams as s (s.listen_port)}
            <tr class="transition-colors hover:bg-surface">
              <td class="gx-td"><span class="gx-chip-mono tabular-nums">:{s.listen_port}</span></td>
              <td class="gx-td font-mono text-xs break-all text-text-muted">{s.upstream_host}:{s.upstream_port}</td>
              <td class="gx-td text-xs text-text-muted">
                {[s.tcp ? 'TCP' : null, s.udp ? 'UDP' : null].filter(Boolean).join(' + ')}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
{:else if hosts.length === 0}
  <EmptyState
    compact
    icon="hosts"
    title={t('hosts.servingSection.emptyHostsTitle')}
    description={t('hosts.servingSection.emptyHostsDesc')}
  />
{:else}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div role="region" aria-label={t('hosts.servingSection.hostsTableAria')} tabindex="0" class="gx-table-wrap">
    <table class="w-full border-collapse text-left text-sm">
      <caption class="sr-only">{t('hosts.servingSection.hostsCaption')}</caption>
      <thead>
        <tr>
          <th scope="col" class="gx-th">{t('hosts.servingSection.colHostname')}</th>
          <th scope="col" class="gx-th">{t('hosts.servingSection.colTarget')}</th>
          <th scope="col" class="gx-th">{t('hosts.servingSection.colTlsProtection')}</th>
        </tr>
      </thead>
      <tbody class="divide-y divide-hairline">
        {#each hosts as h (h.hostname)}
          <tr class="transition-colors hover:bg-surface">
            <td class="gx-td">
              <div class="flex flex-wrap items-center gap-2">
                <span class="font-mono text-xs font-medium break-all text-text">{h.hostname}</span>
                <span class="gx-chip-mono text-[11px] text-text-muted">{hostModeLabel(h)}</span>
              </div>
            </td>
            <td class="gx-td font-mono text-xs break-all text-text-muted">{describeTarget(h)}</td>
            <td class="gx-td">
              <div class="flex flex-wrap items-center gap-1.5">
                {#if h.certificate}
                  <StatusBadge tone="success" label={h.force_https ? t('hosts.servingSection.forceHttpsBadge') : 'TLS'} />
                {:else}
                  <StatusBadge tone="neutral" label="HTTP" />
                {/if}
                {#if h.access_list}
                  <StatusBadge tone="neutral" label="ACL" />
                {/if}
                {#if h.websockets}
                  <StatusBadge tone="neutral" label="WS" />
                {/if}
                {#if h.hsts}
                  <StatusBadge tone="neutral" label="HSTS" />
                {/if}
              </div>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}
