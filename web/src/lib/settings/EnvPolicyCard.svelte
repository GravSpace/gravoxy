<script lang="ts">
  import type { EnvPolicySummary } from '../types';
  import Icons from '../ui/Icons.svelte';

  interface Props {
    envPolicy: EnvPolicySummary | null;
  }

  let { envPolicy }: Props = $props();
</script>

<section class="gx-card p-6">
  <div class="flex items-center gap-2 border-b border-hairline pb-4">
    <Icons name="security-safe" size={16} class="text-accent" />
    <h2 class="text-base font-medium text-text">Kebijakan Lingkungan</h2>
  </div>
  <p class="mt-3 text-xs leading-relaxed text-text-muted">
    Dikonfigurasi lewat environment variable saat proses berjalan dan terkunci (read-only) dari antarmuka web.
  </p>

  {#if envPolicy}
    <dl class="mt-4 divide-y divide-hairline text-sm">
      <div class="py-3">
        <dt class="text-xs font-medium text-text-muted">Listener admin & proxy</dt>
        <dd class="mt-1.5 flex flex-wrap items-center gap-1.5 font-mono text-xs text-text">
          <span class="gx-chip-mono">{envPolicy.admin_addr}</span>
          <span class="gx-chip-mono">{envPolicy.proxy_addr}</span>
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
