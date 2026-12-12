<script lang="ts">
  import type { HostView, StreamView } from '../types';
  import EmptyState from '../ui/EmptyState.svelte';
  import Icons from '../ui/Icons.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';

  interface Props {
    loading: boolean;
    hosts: HostView[];
    streams: StreamView[];
    tab: string;
  }

  let { loading, hosts, streams, tab }: Props = $props();

  function describeHost(h: HostView): string {
    if (h.host_type === 'redirect' && h.redirect) {
      return `${h.redirect.status_code} → ${h.redirect.forward_scheme}://${h.redirect.forward_domain}`;
    }
    if (h.host_type === 'not_found') return '404 Not Found';
    if (h.load_balance && h.load_balance.targets.length > 0) {
      return `LB (${h.load_balance.strategy}) · ${h.load_balance.targets.length} target`;
    }
    return h.upstream || '—';
  }
</script>

<section class="gx-card overflow-hidden">
  <div class="flex items-center justify-between gap-3 border-b border-hairline px-5 py-4">
    <div class="flex items-center gap-2">
      <Icons name="hosts" size={16} class="text-accent" />
      <h2 class="text-base font-medium text-text">Sedang melayani</h2>
    </div>
    <span class="gx-chip-mono tabular-nums">
      {tab === 'streams' ? `${streams.length} stream` : `${hosts.length} host`}
    </span>
  </div>

  {#if loading}
    <p class="p-5 text-sm text-text-muted" role="status">Memuat daftar rute aktif…</p>
  {:else if tab === 'streams'}
    {#if streams.length === 0}
      <EmptyState
        compact
        icon="global"
        title="Belum ada Stream TCP/UDP aktif"
        description="Tambahkan stream pada bagian Draf perubahan lalu terapkan revisi."
      />
    {:else}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div role="region" aria-label="Tabel stream yang sedang melayani" tabindex="0" class="gx-table-wrap">
        <table class="w-full border-collapse text-left text-sm">
          <thead>
            <tr>
              <th scope="col" class="gx-th">Port publik</th>
              <th scope="col" class="gx-th">Tujuan</th>
              <th scope="col" class="gx-th">Protokol</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-hairline">
            {#each streams as s (s.listen_port)}
              <tr class="transition-colors hover:bg-surface">
                <td class="gx-td"><span class="gx-chip-mono">:{s.listen_port}</span></td>
                <td class="gx-td font-mono text-xs break-all">{s.upstream_host}:{s.upstream_port}</td>
                <td class="gx-td text-text-muted">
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
      title="Belum ada host yang melayani trafik pada kategori ini"
      description="Tambahkan host di bagian Draf perubahan di bawah, simpan revisi, lalu tinjau selisih sebelum menerapkan."
    />
  {:else}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div role="region" aria-label="Tabel host yang sedang melayani" tabindex="0" class="gx-table-wrap">
      <table class="w-full border-collapse text-left text-sm">
        <caption class="sr-only">Host yang sedang melayani trafik dari snapshot aktif.</caption>
        <thead>
          <tr>
            <th scope="col" class="gx-th">Hostname</th>
            <th scope="col" class="gx-th">Mode & tujuan</th>
            <th scope="col" class="gx-th">TLS & proteksi</th>
          </tr>
        </thead>
        <tbody class="divide-y divide-hairline">
          {#each hosts as h (h.hostname)}
            <tr class="transition-colors hover:bg-surface">
              <td class="gx-td font-mono text-xs font-medium break-all text-text">{h.hostname}</td>
              <td class="gx-td font-mono text-xs break-all text-text-muted">{describeHost(h)}</td>
              <td class="gx-td">
                <div class="flex flex-wrap items-center gap-1.5">
                  {#if h.certificate}
                    <StatusBadge tone="success" label={h.force_https ? 'HTTPS Paksa' : 'TLS'} />
                  {:else}
                    <StatusBadge tone="neutral" label="HTTP" />
                  {/if}
                  {#if h.access_list}
                    <StatusBadge tone="neutral" label="ACL" />
                  {/if}
                  {#if h.websockets}
                    <StatusBadge tone="neutral" label="WS" />
                  {/if}
                </div>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>
