<script lang="ts">
  import BrandMark from '../ui/BrandMark.svelte';
  import Icons from '../ui/Icons.svelte';

  const previewRows = [
    {
      kind: 'added' as const,
      symbol: '+',
      route: 'api.internal.example',
      detail: '10.0.4.12:8080 · TLS · ACL',
    },
    {
      kind: 'added' as const,
      symbol: '+',
      route: 'app.internal.example',
      detail: 'LB least_conn · 3 target',
    },
    {
      kind: 'changed' as const,
      symbol: '~',
      route: ':5432/tcp',
      detail: '10.0.4.40:5432 · Stream L4',
    },
  ];
</script>

<aside
  aria-label="Ringkasan arsitektur Gravoxy"
  class="hidden flex-col justify-between border-r border-hairline bg-sidebar p-8 text-text lg:flex lg:w-[46%] xl:w-[44%] xl:p-12"
>
  <div class="flex items-center justify-between gap-4">
    <div class="flex items-center gap-3">
      <BrandMark size={32} />
      <div>
        <p class="text-base font-semibold leading-none tracking-tight text-text">Gravoxy</p>
        <p class="mt-1 text-xs leading-none text-text-muted">Edge Proxy Control Plane</p>
      </div>
    </div>
    <span class="gx-chip-mono">Zero-DB Serving</span>
  </div>

  <div class="my-auto space-y-6 py-8">
    <div class="space-y-3">
      <p class="max-w-lg text-3xl font-medium leading-[1.16] tracking-tight text-text">
        Kontrol rute proxy dan TLS lewat snapshot atomik yang teraudit.
      </p>
      <p class="max-w-md text-sm leading-relaxed text-text-muted">
        Perubahan disimpan sebagai draf, diverifikasi selisihnya, lalu dipromosikan ke data plane
        tanpa memutus koneksi aktif.
      </p>
    </div>

    <div class="gx-card overflow-hidden">
      <div class="flex items-center justify-between gap-3 border-b border-hairline bg-surface-inset px-4 py-3 text-xs">
        <span class="inline-flex items-center gap-2 font-mono font-medium text-text">
          <span aria-hidden="true" class="size-2 rounded-full bg-status-success"></span>
          <span>rev-0194a8f2</span>
        </span>
        <span class="font-mono text-text-muted">Draf → Diff → Aktif</span>
      </div>

      <div class="space-y-2 p-4 font-mono text-xs">
        {#each previewRows as row (row.route)}
          <div
            class="flex flex-wrap items-center justify-between gap-2 rounded-[7px] px-3 py-2 {row.kind === 'added'
              ? 'gx-diff-added'
              : 'gx-diff-changed'}"
          >
            <span class="font-medium">{row.symbol} {row.route}</span>
            <span>{row.detail}</span>
          </div>
        {/each}
      </div>

      <div class="grid grid-cols-2 gap-3 border-t border-hairline p-4 text-xs sm:grid-cols-4">
        <div class="gx-inset p-3">
          <p class="text-text-muted">Proxy & LB</p>
          <p class="mt-1 font-medium text-text">HTTP · WS · L4</p>
        </div>
        <div class="gx-inset p-3">
          <p class="text-text-muted">Sertifikat</p>
          <p class="mt-1 font-medium text-text">ACME · Origin CA</p>
        </div>
        <div class="gx-inset p-3">
          <p class="text-text-muted">Proteksi</p>
          <p class="mt-1 font-medium text-text">CIDR · Basic Auth</p>
        </div>
        <div class="gx-inset p-3">
          <p class="text-text-muted">Analitik</p>
          <p class="mt-1 font-medium text-accent">GeoIP · Agent</p>
        </div>
      </div>
    </div>
  </div>

  <div class="flex items-center justify-between gap-4 border-t border-hairline pt-5 text-xs text-text-muted">
    <span class="inline-flex items-center gap-2">
      <Icons name="security-safe" size={14} class="text-accent" />
      <span>Argon2id · Cookie HttpOnly · Validasi Origin</span>
    </span>
    <span class="font-mono">SEC-01..06</span>
  </div>
</aside>
