<script lang="ts">
  interface Props {
    status: {
      database: { reachable: boolean };
      snapshot: { ready: boolean; serving_revision: string | null; consistent: boolean };
      bootstrap_required: boolean;
    } | null;
    loadError?: string | null;
  }

  let { status, loadError = null }: Props = $props();
</script>

{#if loadError}
  <div role="alert" class="rounded-panel border border-status-danger bg-status-danger-bg p-4 text-sm">
    <p class="font-medium text-status-danger">Panel tidak dapat memuat status.</p>
    <p class="mt-1 text-text-muted">
      {loadError}. Proxy publik mungkin masih berjalan dari snapshot terakhir.
    </p>
  </div>
{:else if status}
  {#if !status.database.reachable}
    <div role="status" class="rounded-panel border border-status-warning bg-status-warning-bg p-4 text-sm">
      <p class="font-medium text-status-warning">Database tidak terjangkau — mode baca saja.</p>
      <p class="mt-1 text-text-muted">
        Perubahan tidak dapat disimpan saat ini.
        {#if status.snapshot.ready}
          Trafik aktif tetap dilayani dari snapshot terakhir.
        {:else}
          Tidak ada snapshot yang dimuat.
        {/if}
      </p>
    </div>
  {:else if !status.snapshot.consistent}
    <div role="alert" class="rounded-panel border border-status-warning bg-status-warning-bg p-4 text-sm">
      <p class="font-medium text-status-warning">Status penerapan belum pasti.</p>
      <p class="mt-1 text-text-muted">
        Pointer revisi aktif dan snapshot belum sinkron. Muat ulang sebelum melakukan perubahan.
      </p>
    </div>
  {/if}
{/if}
