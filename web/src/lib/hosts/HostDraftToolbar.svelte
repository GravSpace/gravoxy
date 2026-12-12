<script lang="ts">
  import Icons from '../ui/Icons.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';

  interface Props {
    tab: string;
    dirty: boolean;
    readOnly: boolean;
    busy: boolean;
    onAddHost: () => void;
    onAddStream: () => void;
    onDiscard: () => void;
    onSave: () => void;
  }

  let {
    tab,
    dirty,
    readOnly,
    busy,
    onAddHost,
    onAddStream,
    onDiscard,
    onSave,
  }: Props = $props();
</script>

<div class="flex flex-wrap items-center justify-between gap-3 border-b border-hairline px-5 py-4">
  <div class="flex flex-wrap items-center gap-2.5">
    <h2 class="text-base font-medium text-text">Draf perubahan</h2>
    {#if dirty}
      <StatusBadge tone="warning" label="Belum disimpan" />
    {/if}
  </div>

  <div class="flex flex-wrap items-center gap-2">
    {#if tab === 'streams'}
      <button type="button" disabled={readOnly} onclick={onAddStream} class="gx-btn-outline">
        <Icons name="plus" size={16} />
        <span>Tambah stream</span>
      </button>
    {:else}
      <button type="button" disabled={readOnly} onclick={onAddHost} class="gx-btn-outline">
        <Icons name="plus" size={16} />
        <span>Tambah host</span>
      </button>
    {/if}

    <button type="button" disabled={!dirty || busy} onclick={onDiscard} class="gx-btn-outline">
      Buang draf
    </button>

    <button type="button" disabled={!dirty || readOnly || busy} onclick={onSave} class="gx-btn-primary">
      {busy ? 'Menyimpan…' : 'Simpan revisi'}
    </button>
  </div>
</div>
