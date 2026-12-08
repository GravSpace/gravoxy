<script lang="ts">
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import type { StreamView } from '../types';
  import InlineError from '../ui/InlineError.svelte';
  import ModalShell from '../ui/ModalShell.svelte';

  interface Props {
    open: boolean;
    editing: boolean;
    initial: StreamView;
    existingPorts: number[];
    onSave: (stream: StreamView) => void;
    onClose: () => void;
  }

  let {
    open = $bindable(),
    editing,
    initial,
    existingPorts,
    onSave,
    onClose,
  }: Props = $props();

  let listenPort = $state(3000);
  let upstreamHost = $state('');
  let upstreamPort = $state(8080);
  let tcp = $state(true);
  let udp = $state(false);
  let enabled = $state(true);
  let errorMsg = $state<string | null>(null);

  $effect(() => {
    if (!open) return;
    listenPort = initial.listen_port || 3000;
    upstreamHost = initial.upstream_host;
    upstreamPort = initial.upstream_port || 8080;
    tcp = initial.tcp;
    udp = initial.udp;
    enabled = initial.enabled;
    errorMsg = null;
  });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    const lp = Number(listenPort);
    const up = Number(upstreamPort);
    if (!Number.isInteger(lp) || lp < 1 || lp > 65535) {
      errorMsg = 'Port publik harus antara 1 dan 65535.';
      return;
    }
    if (existingPorts.includes(lp)) {
      errorMsg = `Port ${lp} sudah dipakai di draf stream.`;
      return;
    }
    if (!upstreamHost.trim()) {
      errorMsg = 'Host tujuan wajib diisi.';
      return;
    }
    if (!Number.isInteger(up) || up < 1 || up > 65535) {
      errorMsg = 'Port tujuan harus antara 1 dan 65535.';
      return;
    }
    if (!tcp && !udp) {
      errorMsg = 'Aktifkan minimal TCP atau UDP.';
      return;
    }
    onSave({
      listen_port: lp,
      upstream_host: upstreamHost.trim().toLowerCase(),
      upstream_port: up,
      tcp,
      udp,
      enabled,
    });
    onClose();
  }
</script>

<ModalShell
  bind:open
  icon="global"
  title={editing ? 'Ubah Stream' : 'Tambah Stream TCP/UDP'}
  description="Port publik harus diizinkan oleh GRAVOXY_STREAM_PORTS operator."
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  <form class="flex flex-col gap-4" onsubmit={submit} novalidate>
    <InlineError messages={errorMsg ? [errorMsg] : []} />

    <div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
      <div>
        <label for="stream-listen" class="block text-sm font-medium">Port Publik</label>
        <input id="stream-listen" type="number" min="1" max="65535" bind:value={listenPort} class="gx-input mt-1 font-mono" />
      </div>
      <div>
        <label for="stream-host" class="block text-sm font-medium">Host Tujuan</label>
        <input id="stream-host" bind:value={upstreamHost} placeholder="10.0.0.20" class="gx-input mt-1 font-mono" />
      </div>
      <div>
        <label for="stream-port" class="block text-sm font-medium">Port Tujuan</label>
        <input id="stream-port" type="number" min="1" max="65535" bind:value={upstreamPort} class="gx-input mt-1 font-mono" />
      </div>
    </div>

    <div class="gx-switch-group">
      <div class="gx-switch-row">
        <span class="text-sm font-medium">Protokol TCP</span>
        <Switch bind:checked={tcp} aria-label="Protokol TCP"><SwitchThumb /></Switch>
      </div>
      <div class="gx-switch-row">
        <span class="text-sm font-medium">Protokol UDP</span>
        <Switch bind:checked={udp} aria-label="Protokol UDP"><SwitchThumb /></Switch>
      </div>
      <div class="gx-switch-row">
        <span class="text-sm font-medium">Aktifkan Stream</span>
        <Switch bind:checked={enabled} aria-label="Aktifkan stream"><SwitchThumb /></Switch>
      </div>
    </div>

    <div class="gx-dialog-footer">
      <button type="button" onclick={onClose} class="gx-btn-outline">Batal</button>
      <button type="submit" class="gx-btn-primary">{editing ? 'Perbarui' : 'Tambahkan'}</button>
    </div>
  </form>
</ModalShell>
