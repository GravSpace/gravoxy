<script lang="ts">
  import type { EnvPolicySummary } from '../types';
  import Icons from '../ui/Icons.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';

  interface Props {
    envPolicy: EnvPolicySummary | null;
  }

  let { envPolicy }: Props = $props();
</script>

<section class="gx-bento-tile h-full gap-4">
  <div class="flex items-center gap-2 border-b border-hairline pb-3">
    <Icons name="security-safe" size={16} class="text-accent" />
    <h2 class="text-base font-medium text-text">Kebijakan Lingkungan</h2>
  </div>
  <p class="text-xs leading-relaxed text-text-muted">
    Dikonfigurasi lewat environment variable saat proses berjalan dan terkunci (read-only) dari antarmuka web.
  </p>

  {#if envPolicy}
    <dl class="divide-y divide-hairline text-sm">
      <div class="py-3">
        <dt class="text-xs font-medium text-text-muted">Listener admin & proxy</dt>
        <dd class="mt-1.5 flex flex-wrap items-center gap-1.5 font-mono text-xs text-text">
          <span class="gx-chip-mono">{envPolicy.admin_addr}</span>
          <span class="gx-chip-mono">{envPolicy.proxy_addr}</span>
        </dd>
      </div>
      <div class="py-3">
        <dt class="text-xs font-medium text-text-muted">Database GeoIP MMDB lokal</dt>
        <dd class="mt-1.5 flex flex-wrap items-center gap-1.5">
          <StatusBadge tone={envPolicy.geo_city_loaded ? 'success' : 'neutral'} label={envPolicy.geo_city_loaded ? 'City aktif' : 'City tidak dimuat'} />
          <StatusBadge tone={envPolicy.geo_asn_loaded ? 'success' : 'neutral'} label={envPolicy.geo_asn_loaded ? 'ASN aktif' : 'ASN tidak dimuat'} />
        </dd>
      </div>
      <div class="py-3">
        <dt class="font-mono text-xs text-text-muted">GRAVOXY_TRUSTED_PROXIES</dt>
        <dd class="mt-1 font-mono text-xs leading-relaxed break-all text-text">
          {envPolicy.trusted_proxies.length > 0 ? envPolicy.trusted_proxies.join(', ') : '(kosong — hanya peer.ip())'}
        </dd>
      </div>
      <div class="py-3">
        <dt class="font-mono text-xs text-text-muted">GRAVOXY_UPSTREAM_NETWORKS</dt>
        <dd class="mt-1 font-mono text-xs leading-relaxed break-all text-text">
          {envPolicy.upstream_networks.length > 0 ? envPolicy.upstream_networks.join(', ') : '(kosong / tertutup)'}
        </dd>
      </div>
      <div class="py-3">
        <dt class="font-mono text-xs text-text-muted">GRAVOXY_UPSTREAM_PORTS</dt>
        <dd class="mt-1 font-mono text-xs leading-relaxed text-text">
          {envPolicy.upstream_ports.length > 0 ? envPolicy.upstream_ports.join(', ') : '(default)'}
        </dd>
      </div>
      <div class="py-3">
        <dt class="font-mono text-xs text-text-muted">GRAVOXY_STREAM_PORTS</dt>
        <dd class="mt-1 font-mono text-xs leading-relaxed text-text">
          {envPolicy.stream_ports.length > 0 ? envPolicy.stream_ports.join(', ') : '(nonaktif / tidak diizinkan)'}
        </dd>
      </div>
    </dl>
  {/if}
</section>
