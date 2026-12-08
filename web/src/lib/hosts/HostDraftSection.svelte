<script lang="ts">
  import type { HostDraft, StreamView } from '../types';
  import EmptyState from '../ui/EmptyState.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';

  interface Props {
    tab: string;
    drafts: HostDraft[];
    streamDrafts: StreamView[];
    readOnly: boolean;
    onEditHost: (index: number) => void;
    onToggleHost: (index: number) => void;
    onRemoveHost: (index: number) => void;
    onEditStream: (index: number) => void;
    onToggleStream: (index: number) => void;
    onRemoveStream: (index: number) => void;
  }

  let {
    tab,
    drafts,
    streamDrafts,
    readOnly,
    onEditHost,
    onToggleHost,
    onRemoveHost,
    onEditStream,
    onToggleStream,
    onRemoveStream,
  }: Props = $props();

  function targetLabel(d: HostDraft): string {
    if (d.host_type === 'redirect' && d.redirect) {
      return `${d.redirect.status_code} → ${d.redirect.forward_scheme}://${d.redirect.forward_domain}`;
    }
    if (d.host_type === 'not_found') return '404 Not Found';
    if (d.load_balance && d.load_balance.targets.length > 0) {
      return `LB (${d.load_balance.strategy}) · ${d.load_balance.targets.length} target`;
    }
    return d.upstream || '—';
  }
</script>

{#if tab === 'streams'}
  {#if streamDrafts.length === 0}
    <p class="p-5 text-sm text-text-muted">Draf stream kosong. Tambah stream TCP/UDP untuk mulai.</p>
  {:else}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div role="region" aria-label="Tabel draf stream" tabindex="0" class="overflow-x-auto">
      <table class="w-full border-collapse text-left text-sm">
        <thead>
          <tr>
            <th scope="col" class="gx-th">Port</th>
            <th scope="col" class="gx-th">Tujuan</th>
            <th scope="col" class="gx-th">Protokol</th>
            <th scope="col" class="gx-th">Status</th>
            <th scope="col" class="gx-th text-right">Tindakan</th>
          </tr>
        </thead>
        <tbody class="divide-y divide-hairline">
          {#each streamDrafts as s, index (index)}
            <tr class="transition-colors hover:bg-surface/60">
              <td class="gx-td"><span class="gx-chip-mono">:{s.listen_port}</span></td>
              <td class="gx-td font-mono text-xs break-all">{s.upstream_host}:{s.upstream_port}</td>
              <td class="gx-td text-text-muted">
                {[s.tcp ? 'TCP' : null, s.udp ? 'UDP' : null].filter(Boolean).join(' + ')}
              </td>
              <td class="gx-td">
                <StatusBadge tone={s.enabled ? 'neutral' : 'warning'} label={s.enabled ? 'Aktif' : 'Nonaktif'} />
              </td>
              <td class="gx-td text-right">
                <div class="inline-flex flex-wrap justify-end gap-2">
                  <button type="button" disabled={readOnly} onclick={() => onEditStream(index)} class="gx-btn-outline">Ubah</button>
                  <button type="button" disabled={readOnly} onclick={() => onToggleStream(index)} class="gx-btn-outline">
                    {s.enabled ? 'Nonaktifkan' : 'Aktifkan'}
                  </button>
                  <button type="button" disabled={readOnly} onclick={() => onRemoveStream(index)} class="gx-btn-outline text-status-danger">Hapus</button>
                </div>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
{:else if drafts.length === 0}
  <EmptyState
    icon="layer"
    title="Draf host kosong pada filter ini"
    description="Tambahkan konfigurasi Proxy, Load Balance, Redirect, atau 404 Host baru untuk mulai menyusun revisi."
  />
{:else}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div role="region" aria-label="Tabel draf perubahan host" tabindex="0" class="overflow-x-auto">
    <table class="w-full border-collapse text-left text-sm">
      <thead>
        <tr>
          <th scope="col" class="gx-th">Hostname</th>
          <th scope="col" class="gx-th">Tujuan</th>
          <th scope="col" class="gx-th">Status</th>
          <th scope="col" class="gx-th text-right">Tindakan</th>
        </tr>
      </thead>
      <tbody class="divide-y divide-hairline">
        {#each drafts as d, index (index)}
          <tr class="transition-colors hover:bg-surface/60">
            <td class="gx-td font-mono text-xs font-medium break-all">{d.hostname}</td>
            <td class="gx-td font-mono text-xs text-text-muted break-all">{targetLabel(d)}</td>
            <td class="gx-td">
              <StatusBadge tone={d.enabled ? 'neutral' : 'warning'} label={d.enabled ? 'Aktif' : 'Nonaktif'} />
            </td>
            <td class="gx-td text-right">
              <div class="inline-flex flex-wrap justify-end gap-2">
                <button type="button" disabled={readOnly} onclick={() => onEditHost(index)} class="gx-btn-outline">Ubah</button>
                <button type="button" disabled={readOnly} onclick={() => onToggleHost(index)} class="gx-btn-outline">
                  {d.enabled ? 'Nonaktifkan' : 'Aktifkan'}
                </button>
                <button type="button" disabled={readOnly} onclick={() => onRemoveHost(index)} class="gx-btn-outline text-status-danger">Hapus</button>
              </div>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}
