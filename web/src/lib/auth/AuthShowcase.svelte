<script lang="ts">
  import Icons from '../ui/Icons.svelte';

  const capabilities = [
    {
      icon: 'hosts' as const,
      title: 'Proxy Host & Load Balance',
      detail: 'Round-robin, IP Hash, Least Connections, dan Redirect 301/302.',
    },
    {
      icon: 'lock' as const,
      title: 'Access Lists & Basic Auth',
      detail: 'Filter IP/CIDR serta verifikasi kredensial Argon2id di data plane.',
    },
    {
      icon: 'shield' as const,
      title: 'TLS Otomatis & Cloudflare',
      detail: "Let's Encrypt HTTP-01 / DNS-01 dan penerbitan Cloudflare Origin CA.",
    },
    {
      icon: 'global' as const,
      title: 'TCP/UDP Streams Terbatas',
      detail: 'Forwarding layer-4 dengan rentang port yang dikunci operator.',
    },
  ];
</script>

<aside
  aria-label="Ringkasan arsitektur Gravoxy"
  class="hidden flex-col justify-between border-r border-chrome-border bg-chrome p-8 text-chrome-text lg:flex lg:w-[46%] xl:w-[44%] xl:p-12"
>
  <div class="flex items-center justify-between gap-4">
    <div class="flex items-center gap-3">
      <span
        aria-hidden="true"
        class="inline-flex size-8 items-center justify-center rounded-[7px] bg-chrome-accent text-xs font-semibold text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.2)]"
      >
        G
      </span>
      <div>
        <p class="text-base font-semibold tracking-tight text-chrome-text">Gravoxy</p>
        <p class="text-xs text-chrome-muted">Edge Proxy Control Plane</p>
      </div>
    </div>
    <span class="rounded-[6px] border border-chrome-border bg-chrome-surface px-2.5 py-1 font-mono text-xs text-chrome-muted">
      Snapshot Atomik
    </span>
  </div>

  <div class="my-auto space-y-6 py-8">
    <div class="space-y-3">
      <p class="text-3xl font-semibold leading-tight tracking-tight text-chrome-text">
        Kontrol rute proxy dan TLS dengan revisi yang dapat diaudit.
      </p>
      <p class="max-w-md text-sm leading-relaxed text-chrome-muted">
        Setiap perubahan konfigurasi disimpan sebagai draf, diverifikasi selisihnya, lalu dipromosikan
        secara atomik ke data plane tanpa memutus trafik berjalan.
      </p>
    </div>

    <div class="rounded-panel border border-chrome-border bg-chrome-surface p-5">
      <div class="flex items-center justify-between gap-2.5 border-b border-chrome-border pb-4 text-xs font-medium text-chrome-muted">
        <span class="inline-flex items-center gap-1.5 text-chrome-text">
          <Icons name="layer" size={14} class="text-chrome-muted" />
          <span>1. Draf</span>
        </span>
        <span aria-hidden="true" class="h-px flex-1 bg-chrome-border"></span>
        <span class="inline-flex items-center gap-1.5 text-chrome-text">
          <Icons name="security-safe" size={14} class="text-chrome-muted" />
          <span>2. Tinjau Diff</span>
        </span>
        <span aria-hidden="true" class="h-px flex-1 bg-chrome-border"></span>
        <span class="inline-flex items-center gap-1.5 text-chrome-text">
          <Icons name="activity" size={14} class="text-chrome-accent" />
          <span>3. Aktif</span>
        </span>
      </div>

      <ul class="mt-4 space-y-3.5">
        {#each capabilities as item (item.title)}
          <li class="flex items-start gap-3">
            <span class="mt-0.5 inline-flex size-8 shrink-0 items-center justify-center rounded-control border border-chrome-border bg-chrome text-chrome-muted">
              <Icons name={item.icon} size={15} />
            </span>
            <div>
              <p class="text-sm font-medium text-chrome-text">{item.title}</p>
              <p class="text-xs leading-relaxed text-chrome-muted">{item.detail}</p>
            </div>
          </li>
        {/each}
      </ul>
    </div>
  </div>

  <div class="flex items-center justify-between gap-4 border-t border-chrome-border pt-5 text-xs text-chrome-muted">
    <span>Argon2id · Cookie HttpOnly · Validasi Origin</span>
    <span class="font-mono">SEC-01..06</span>
  </div>
</aside>
