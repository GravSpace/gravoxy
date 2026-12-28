<script lang="ts">
  import type { DashboardSummary, Screen } from '../types';
  import Icons from '../ui/Icons.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';

  interface Props {
    certificates: DashboardSummary['expiring_certificates'];
    onNavigate: (screen: Screen) => void;
  }

  let { certificates, onNavigate }: Props = $props();

  function daysLeft(isoDate: string): number {
    const ms = Date.parse(isoDate) - Date.now();
    return Math.max(0, Math.ceil(ms / 86_400_000));
  }
</script>

<section class="gx-card flex h-full flex-col p-5">
  <div class="flex flex-wrap items-center justify-between gap-3">
    <div>
      <h2 class="text-base font-medium text-text">Kesehatan Sertifikat TLS</h2>
      <p class="mt-0.5 text-xs text-text-muted">
        Pemantauan sertifikat yang mendekati masa kedaluwarsa dalam 30 hari.
      </p>
    </div>
    <button type="button" onclick={() => onNavigate('certificates')} class="gx-btn-outline">
      <Icons name="shield" size={15} />
      <span>Kelola TLS</span>
    </button>
  </div>

  {#if certificates.length === 0}
    <div class="gx-inset mt-4 flex items-center justify-between gap-3 px-4 py-3.5 text-sm">
      <div class="flex items-center gap-2.5 text-text">
        <span aria-hidden="true" class="size-2 shrink-0 rounded-full bg-status-success"></span>
        <span>Seluruh sertifikat berada di luar jendela kedaluwarsa 30 hari.</span>
      </div>
      <StatusBadge tone="success" label="Aman" />
    </div>
  {:else}
    <ul class="mt-4 divide-y divide-hairline border-t border-hairline">
      {#each certificates as cert (cert.id)}
        <li class="flex flex-wrap items-center justify-between gap-3 py-3 text-sm">
          <div class="min-w-0">
            <p class="truncate font-medium text-text">{cert.label}</p>
            <p class="mt-0.5 font-mono text-xs text-text-muted">{cert.not_after.slice(0, 10)}</p>
          </div>
          <StatusBadge tone="warning" label="{daysLeft(cert.not_after)} hari lagi" />
        </li>
      {/each}
    </ul>
  {/if}
</section>
