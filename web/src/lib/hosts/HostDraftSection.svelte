<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { HostDraft, HostView, StreamView } from '../types';
  import EmptyState from '../ui/EmptyState.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import HostRowActions from './HostRowActions.svelte';
  import { describeTarget, hostModeLabel, type RowChangeKind } from './host-diff';

  interface Props {
    tab: string;
    drafts: HostDraft[];
    removedHosts: HostView[];
    statusByHost: Map<string, RowChangeKind>;
    streamDrafts: StreamView[];
    removedStreams: StreamView[];
    statusByPort: Map<number, RowChangeKind>;
    readOnly: boolean;
    onEditHost: (index: number) => void;
    onCloneHost: (index: number) => void;
    onToggleHost: (index: number) => void;
    onRemoveHost: (index: number) => void;
    onRestoreHost: (host: HostView) => void;
    onEditStream: (index: number) => void;
    onToggleStream: (index: number) => void;
    onRemoveStream: (index: number) => void;
    onRestoreStream: (stream: StreamView) => void;
  }

  let {
    tab,
    drafts,
    removedHosts,
    statusByHost,
    streamDrafts,
    removedStreams,
    statusByPort,
    readOnly,
    onEditHost,
    onCloneHost,
    onToggleHost,
    onRemoveHost,
    onRestoreHost,
    onEditStream,
    onToggleStream,
    onRemoveStream,
    onRestoreStream,
  }: Props = $props();
</script>

{#if tab === 'streams'}
  {#if streamDrafts.length === 0 && removedStreams.length === 0}
    <EmptyState
      compact
      icon="global"
      title={t('hosts.draft.emptyStreamsTitle')}
      description={t('hosts.draft.emptyStreamsDesc')}
    />
  {:else}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div role="region" aria-label={t('hosts.draft.streamsTableAria')} tabindex="0" class="gx-table-wrap">
      <table class="w-full border-collapse text-left text-sm">
        <thead>
          <tr>
            <th scope="col" class="gx-th">{t('hosts.draft.colPort')}</th>
            <th scope="col" class="gx-th">{t('hosts.draft.colTarget')}</th>
            <th scope="col" class="gx-th">{t('hosts.draft.colProtocol')}</th>
            <th scope="col" class="gx-th">{t('hosts.draft.colStatus')}</th>
            <th scope="col" class="gx-th text-right">{t('hosts.draft.colActions')}</th>
          </tr>
        </thead>
        <tbody class="divide-y divide-hairline">
          {#each streamDrafts as s, index (s.listen_port)}
            {@const change = statusByPort.get(s.listen_port) ?? 'unchanged'}
            <tr class="transition-colors hover:bg-surface">
              <td class="gx-td">
                <div class="flex flex-wrap items-center gap-2">
                  <span class="gx-chip-mono tabular-nums">:{s.listen_port}</span>
                  {#if change === 'added'}
                    <StatusBadge tone="success" label={t('hosts.diff.added')} />
                  {:else if change === 'changed'}
                    <StatusBadge tone="warning" label={t('hosts.diff.changed')} />
                  {/if}
                </div>
              </td>
              <td class="gx-td font-mono text-xs break-all text-text-muted">{s.upstream_host}:{s.upstream_port}</td>
              <td class="gx-td text-xs text-text-muted">
                {[s.tcp ? 'TCP' : null, s.udp ? 'UDP' : null].filter(Boolean).join(' + ')}
              </td>
              <td class="gx-td">
                <StatusBadge tone={s.enabled ? 'success' : 'warning'} label={s.enabled ? t('common.active') : t('common.inactive')} />
              </td>
              <td class="gx-td text-right">
                <HostRowActions
                  targetLabel={`:${s.listen_port}`}
                  enabled={s.enabled}
                  disabled={readOnly}
                  onEdit={() => onEditStream(index)}
                  onToggle={() => onToggleStream(index)}
                  onRemove={() => onRemoveStream(index)}
                />
              </td>
            </tr>
          {/each}
          {#each removedStreams as s (s.listen_port)}
            <tr class="bg-surface-inset/40 opacity-75">
              <td class="gx-td">
                <div class="flex flex-wrap items-center gap-2">
                  <span class="gx-chip-mono line-through tabular-nums">:{s.listen_port}</span>
                  <StatusBadge tone="danger" label={t('hosts.diff.removed')} />
                </div>
              </td>
              <td class="gx-td font-mono text-xs break-all text-text-subtle line-through">{s.upstream_host}:{s.upstream_port}</td>
              <td class="gx-td text-xs text-text-subtle">
                {[s.tcp ? 'TCP' : null, s.udp ? 'UDP' : null].filter(Boolean).join(' + ')}
              </td>
              <td class="gx-td text-xs text-text-subtle">—</td>
              <td class="gx-td text-right">
                <button type="button" disabled={readOnly} onclick={() => onRestoreStream(s)} class="gx-btn-sm">
                  {t('hosts.diff.restore')}
                </button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
{:else if drafts.length === 0 && removedHosts.length === 0}
  <EmptyState
    compact
    icon="layer"
    title={t('hosts.draft.emptyHostsTitle')}
    description={t('hosts.draft.emptyHostsDesc')}
  />
{:else}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div role="region" aria-label={t('hosts.draft.hostsTableAria')} tabindex="0" class="gx-table-wrap">
    <table class="w-full border-collapse text-left text-sm">
      <thead>
        <tr>
          <th scope="col" class="gx-th">{t('hosts.draft.colHostname')}</th>
          <th scope="col" class="gx-th">{t('hosts.draft.colTarget')}</th>
          <th scope="col" class="gx-th">{t('hosts.servingSection.colTlsProtection')}</th>
          <th scope="col" class="gx-th">{t('hosts.draft.colStatus')}</th>
          <th scope="col" class="gx-th text-right">{t('hosts.draft.colActions')}</th>
        </tr>
      </thead>
      <tbody class="divide-y divide-hairline">
        {#each drafts as d, index (d.hostname)}
          {@const change = statusByHost.get(d.hostname) ?? 'unchanged'}
          <tr class="transition-colors hover:bg-surface">
            <td class="gx-td">
              <div class="flex flex-wrap items-center gap-2">
                <span class="font-mono text-xs font-medium break-all text-text">{d.hostname}</span>
                <span class="gx-chip-mono text-[11px] text-text-muted">{hostModeLabel(d)}</span>
                {#if change === 'added'}
                  <StatusBadge tone="success" label={t('hosts.diff.added')} />
                {:else if change === 'changed'}
                  <StatusBadge tone="warning" label={t('hosts.diff.changed')} />
                {/if}
              </div>
            </td>
            <td class="gx-td font-mono text-xs break-all text-text-muted">{describeTarget(d)}</td>
            <td class="gx-td">
              <div class="flex flex-wrap items-center gap-1.5">
                {#if d.certificate}
                  <StatusBadge tone="success" label={d.force_https ? t('hosts.servingSection.forceHttpsBadge') : 'TLS'} />
                {:else}
                  <StatusBadge tone="neutral" label="HTTP" />
                {/if}
                {#if d.access_list}
                  <StatusBadge tone="neutral" label="ACL" />
                {/if}
                {#if d.websockets}
                  <StatusBadge tone="neutral" label="WS" />
                {/if}
                {#if d.hsts}
                  <StatusBadge tone="neutral" label="HSTS" />
                {/if}
              </div>
            </td>
            <td class="gx-td">
              <StatusBadge tone={d.enabled ? 'success' : 'warning'} label={d.enabled ? t('common.active') : t('common.inactive')} />
            </td>
            <td class="gx-td text-right">
              <HostRowActions
                targetLabel={d.hostname}
                enabled={d.enabled}
                disabled={readOnly}
                canClone
                onEdit={() => onEditHost(index)}
                onClone={() => onCloneHost(index)}
                onToggle={() => onToggleHost(index)}
                onRemove={() => onRemoveHost(index)}
              />
            </td>
          </tr>
        {/each}
        {#each removedHosts as h (h.hostname)}
          <tr class="bg-surface-inset/40 opacity-75">
            <td class="gx-td">
              <div class="flex flex-wrap items-center gap-2">
                <span class="font-mono text-xs font-medium break-all text-text-subtle line-through">{h.hostname}</span>
                <span class="gx-chip-mono text-[11px] text-text-subtle">{hostModeLabel(h)}</span>
                <StatusBadge tone="danger" label={t('hosts.diff.removed')} />
              </div>
            </td>
            <td class="gx-td font-mono text-xs break-all text-text-subtle line-through">{describeTarget(h)}</td>
            <td class="gx-td text-xs text-text-subtle">—</td>
            <td class="gx-td text-xs text-text-subtle">—</td>
            <td class="gx-td text-right">
              <button type="button" disabled={readOnly} onclick={() => onRestoreHost(h)} class="gx-btn-sm">
                {t('hosts.diff.restore')}
              </button>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}
