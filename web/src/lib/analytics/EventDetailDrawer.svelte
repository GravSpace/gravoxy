<script lang="ts">
  import {
    Drawer,
    DrawerBackdrop,
    DrawerClose,
    DrawerContent,
    DrawerTitle,
  } from '@ui-sdk/svelte/drawer';
  import { t } from '../i18n/index.svelte';
  import Icons from '../ui/Icons.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import { formatTimestamp } from '../ui/format';
  import { formatBytes, outcomeLabel, outcomeTone, statusTone } from './format';
  import type { AccessEventRow } from './types';

  interface Props {
    event: AccessEventRow | null;
    onClose: () => void;
    onFilterHost: (host: string) => void;
    onFilterIp: (ip: string) => void;
  }

  let { event, onClose, onFilterHost, onFilterIp }: Props = $props();
</script>

<Drawer
  side="right"
  open={event !== null}
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
  preventEdgeSwipe
>
  <DrawerBackdrop />
  <DrawerContent class="w-[min(100vw,28rem)] overflow-y-auto p-6">
    {#if event}
      <div class="flex items-start justify-between gap-3 border-b border-hairline pb-4">
        <div class="min-w-0">
          <DrawerTitle class="text-base font-medium text-text">{t('analytics.drawer.title', { id: event.id })}</DrawerTitle>
          <p class="mt-0.5 font-mono text-xs text-text-muted">{formatTimestamp(event.created_at)}</p>
        </div>
        <DrawerClose
          aria-label={t('analytics.drawer.closeAria')}
          class="inline-flex min-h-11 min-w-11 shrink-0 cursor-pointer items-center justify-center rounded-control text-text-muted transition-colors hover:bg-surface-inset hover:text-text"
        >
          <Icons name="x" size={17} />
        </DrawerClose>
      </div>

      <div class="mt-4 flex flex-wrap items-center gap-2">
        <StatusBadge tone={statusTone(event.status)} label={`${event.status}`} />
        <StatusBadge tone={outcomeTone(event.outcome)} label={outcomeLabel(event.outcome)} />
        <span class="gx-chip-mono uppercase">{event.method}</span>
        <span class="gx-chip-mono">{event.scheme}</span>
      </div>

      <dl class="mt-5 divide-y divide-hairline text-xs">
        <div class="py-3">
          <dt class="text-text-muted">{t('analytics.drawer.hostPath')}</dt>
          <dd class="mt-1 font-mono break-all text-text">{event.host}{event.path}</dd>
          {#if event.query_redacted}
            <dd class="mt-1 font-mono break-all text-text-muted">?{event.query_redacted}</dd>
          {/if}
        </div>
        <div class="grid grid-cols-2 gap-3 py-3">
          <div>
            <dt class="text-text-muted">{t('analytics.drawer.clientIp', { scope: event.ip_scope })}</dt>
            <dd class="mt-1 font-mono text-text">{event.client_ip}</dd>
          </div>
          <div>
            <dt class="text-text-muted">{t('analytics.drawer.actor')}</dt>
            <dd class="mt-1 font-mono text-text">{event.actor}</dd>
          </div>
        </div>
        <div class="grid grid-cols-2 gap-3 py-3">
          <div>
            <dt class="text-text-muted">{t('analytics.drawer.location')}</dt>
            <dd class="mt-1 text-text">
              {event.city ? `${event.city}, ` : ''}{event.country ?? t('analytics.drawer.unknown')}
            </dd>
          </div>
          <div>
            <dt class="text-text-muted">{t('analytics.drawer.asn')}</dt>
            <dd class="mt-1 text-text">
              {event.asn ? `AS${event.asn} · ` : ''}{event.asn_org ?? t('analytics.drawer.unknown')}
            </dd>
          </div>
        </div>
        <div class="grid grid-cols-2 gap-3 py-3">
          <div>
            <dt class="text-text-muted">{t('analytics.drawer.latency')}</dt>
            <dd class="mt-1 font-mono tabular-nums text-text">{event.latency_ms} ms</dd>
          </div>
          <div>
            <dt class="text-text-muted">{t('analytics.drawer.respSize')}</dt>
            <dd class="mt-1 font-mono tabular-nums text-text">{formatBytes(event.resp_bytes)}</dd>
          </div>
        </div>
        <div class="py-3">
          <dt class="text-text-muted">{t('analytics.drawer.agentOs')}</dt>
          <dd class="mt-1 text-text">{event.agent_name} ({event.agent_kind}) · {event.os_name}</dd>
          {#if event.user_agent}
            <dd class="mt-1 font-mono break-all text-text-muted">{event.user_agent}</dd>
          {/if}
        </div>
        <div class="py-3">
          <dt class="text-text-muted">{t('analytics.drawer.originReferer')}</dt>
          <dd class="mt-1 font-mono break-all text-text">{event.origin ?? '—'}</dd>
          <dd class="mt-1 font-mono break-all text-text-muted">{event.referer ?? t('analytics.drawer.directNone')}</dd>
        </div>
        {#if event.upstream || event.acl_id}
          <div class="grid grid-cols-2 gap-3 py-3">
            <div>
              <dt class="text-text-muted">{t('analytics.drawer.upstream')}</dt>
              <dd class="mt-1 font-mono break-all text-text">{event.upstream ?? '—'}</dd>
            </div>
            <div>
              <dt class="text-text-muted">{t('analytics.drawer.aclId')}</dt>
              <dd class="mt-1 font-mono break-all text-text">{event.acl_id ?? '—'}</dd>
            </div>
          </div>
        {/if}
      </dl>

      <div class="mt-6 flex flex-wrap gap-2 border-t border-hairline pt-4">
        <button
          type="button"
          onclick={() => {
            onFilterHost(event.host);
            onClose();
          }}
          class="gx-btn-outline"
        >
          {t('analytics.drawer.filterHost')}
        </button>
        <button
          type="button"
          onclick={() => {
            onFilterIp(event.client_ip);
            onClose();
          }}
          class="gx-btn-outline"
        >
          {t('analytics.drawer.filterIp')}
        </button>
      </div>
    {/if}
  </DrawerContent>
</Drawer>
