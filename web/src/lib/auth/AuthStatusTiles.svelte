<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { StatusBody } from '../types';
  import Icons from '../ui/Icons.svelte';

  interface Props {
    status: StatusBody | null;
    mode: 'login' | 'setup';
  }

  let { status, mode }: Props = $props();

  const shortRev = $derived.by(() => {
    const rev = status?.snapshot.serving_revision;
    if (!rev) return null;
    return rev.length <= 12 ? rev : `${rev.slice(0, 8)}…${rev.slice(-4)}`;
  });

  const snapshotDotClass = $derived(
    status === null
      ? 'bg-text-subtle'
      : status.snapshot.ready && status.snapshot.consistent
        ? 'bg-status-success'
        : 'bg-status-warning',
  );

  const dbDotClass = $derived(
    status === null
      ? 'bg-text-subtle'
      : status.database.reachable
        ? 'bg-status-success'
        : 'bg-status-danger',
  );

  const snapshotText = $derived(
    status === null
      ? t('auth.connecting')
      : status.snapshot.ready
        ? t('auth.snapshotReady')
        : t('auth.snapshotInactive'),
  );

  const dbText = $derived(
    status === null
      ? t('auth.connecting')
      : status.database.reachable
        ? t('auth.dbConnected')
        : t('auth.dbDisconnected'),
  );
</script>

<div class="gx-bento-tile gx-bento-tile-compact col-span-1 sm:col-span-4 justify-between gap-2">
  <div class="flex items-center gap-1.5 text-xs text-text-muted">
    <Icons name="layer" size={14} class="text-text-subtle" />
    <span>{t('auth.snapshotTitle')}</span>
  </div>
  <div class="flex min-w-0 items-center justify-between gap-2">
    <span class="flex min-w-0 items-center gap-2 text-xs font-medium text-text">
      <span aria-hidden="true" class="size-1.5 shrink-0 rounded-full {snapshotDotClass}"></span>
      <span class="truncate">{snapshotText}</span>
    </span>
    {#if shortRev}
      <span
        class="shrink-0 font-mono text-[11px] tabular-nums text-text-muted"
        title={status?.snapshot.serving_revision ?? undefined}
      >
        {shortRev}
      </span>
    {/if}
  </div>
</div>

<div class="gx-bento-tile gx-bento-tile-compact col-span-1 sm:col-span-4 justify-between gap-2">
  <div class="flex items-center gap-1.5 text-xs text-text-muted">
    <Icons name="hosts" size={14} class="text-text-subtle" />
    <span>{t('auth.dbTitle')}</span>
  </div>
  <div class="flex min-w-0 items-center justify-between gap-2">
    <span class="flex min-w-0 items-center gap-2 text-xs font-medium text-text">
      <span aria-hidden="true" class="size-1.5 shrink-0 rounded-full {dbDotClass}"></span>
      <span class="truncate">{dbText}</span>
    </span>
    {#if status?.database.reachable && status.database.schema_version !== null}
      <span class="shrink-0 font-mono text-[11px] tabular-nums text-text-muted">
        {t('auth.dbSchema', { version: status.database.schema_version })}
      </span>
    {/if}
  </div>
</div>

<div class="gx-bento-tile gx-bento-tile-compact col-span-2 sm:col-span-4 justify-between gap-2">
  <div class="flex items-center gap-1.5 text-xs text-text-muted">
    <Icons name="users" size={14} class="text-text-subtle" />
    <span>{t('auth.accessNoteTitle')}</span>
  </div>
  <p class="truncate text-xs font-medium text-text">
    {mode === 'setup' ? t('auth.accessNoteSetup') : t('auth.accessNoteLogin')}
  </p>
</div>
