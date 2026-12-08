<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import type {
    AccessListView,
    CertificateView,
    HostDraft,
    HostType,
    LbStrategy,
    RedirectScheme,
  } from '../types';
  import InlineError from '../ui/InlineError.svelte';
  import ModalShell from '../ui/ModalShell.svelte';
  import SelectField from '../ui/SelectField.svelte';
  import HostPoolFields from './HostPoolFields.svelte';
  import {
    buildHostDraft,
    HOST_TYPE_OPTIONS,
    REDIRECT_CODE_OPTIONS,
    REDIRECT_SCHEME_OPTIONS,
    validateHostForm,
  } from './host-form';

  interface Props {
    open: boolean;
    editing: boolean;
    initial: HostDraft;
    certificates: CertificateView[];
    accessLists: AccessListView[];
    existingHostnames: string[];
    onSave: (draft: HostDraft) => void;
    onClose: () => void;
  }

  let {
    open = $bindable(),
    editing,
    initial,
    certificates,
    accessLists,
    existingHostnames,
    onSave,
    onClose,
  }: Props = $props();

  let hostname = $state('');
  let hostType = $state<HostType>('proxy');
  let useLoadBalance = $state(false);
  let upstream = $state('');
  let lbStrategy = $state<LbStrategy>('round_robin');
  let lbTargets = $state<{ upstream: string; weight: number }[]>([
    { upstream: '', weight: 1 },
    { upstream: '', weight: 1 },
  ]);
  let redirectScheme = $state<RedirectScheme>('https');
  let redirectDomain = $state('');
  let redirectCode = $state(301);
  let preservePath = $state(true);
  let accessList = $state('');
  let certificate = $state('');
  let forceHttps = $state(false);
  let websockets = $state(false);
  let blockExploits = $state(false);
  let enabled = $state(true);
  let fieldErrors = $state<Record<string, string>>({});

  const aclOptions = $derived([
    { value: '', label: 'Publik (tanpa ACL)' },
    ...accessLists.map((acl) => ({ value: acl.id, label: acl.name })),
  ]);

  const certOptions = $derived([
    { value: '', label: 'Tanpa TLS' },
    ...certificates.map((cert) => ({
      value: cert.id,
      label: cert.label,
      description: cert.dns_names.join(', '),
    })),
  ]);

  $effect(() => {
    if (!open) return;
    hostname = initial.hostname;
    hostType = initial.host_type;
    useLoadBalance = Boolean(initial.load_balance && initial.load_balance.targets.length > 0);
    upstream = initial.upstream;
    lbStrategy = initial.load_balance?.strategy ?? 'round_robin';
    lbTargets =
      initial.load_balance && initial.load_balance.targets.length > 0
        ? initial.load_balance.targets.map((t) => ({ ...t }))
        : [
            { upstream: initial.upstream || '', weight: 1 },
            { upstream: '', weight: 1 },
          ];
    redirectScheme = initial.redirect?.forward_scheme ?? 'https';
    redirectDomain = initial.redirect?.forward_domain ?? '';
    redirectCode = initial.redirect?.status_code ?? 301;
    preservePath = initial.redirect?.preserve_path ?? true;
    accessList = initial.access_list ?? '';
    certificate = initial.certificate ?? '';
    forceHttps = initial.force_https;
    websockets = initial.websockets;
    blockExploits = initial.block_exploits;
    enabled = initial.enabled;
    fieldErrors = {};
  });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    const formInput = {
      hostname,
      hostType,
      useLoadBalance,
      upstream,
      lbStrategy,
      lbTargets,
      redirectScheme,
      redirectDomain,
      redirectCode,
      preservePath,
      accessList,
      certificate,
      forceHttps,
      websockets,
      blockExploits,
      enabled,
      existingHostnames,
    };
    const errors = validateHostForm(formInput);
    fieldErrors = errors;
    if (Object.keys(errors).length > 0) return;

    onSave(buildHostDraft(formInput));
    onClose();
  }
</script>

<ModalShell
  bind:open
  icon="hosts"
  title={editing ? 'Ubah Host' : 'Tambah Host'}
  description="Perubahan masuk ke draf dan tidak memengaruhi trafik sebelum revisi diterapkan."
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  <form class="flex flex-col gap-4" onsubmit={submit} novalidate>
    <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
      <Field name="hostname" invalid={fieldErrors.hostname ? true : undefined}>
        <FieldLabel for="host-hostname" class="block text-sm font-medium">Hostname</FieldLabel>
        <Input id="host-hostname" bind:value={hostname} placeholder="app.example.com" class="gx-input mt-1 font-mono" />
        <InlineError messages={fieldErrors.hostname ? [fieldErrors.hostname] : []} />
      </Field>

      <div>
        <label for="host-type" class="block text-sm font-medium">Tipe Host</label>
        <div class="mt-1">
          <SelectField
            id="host-type"
            value={hostType}
            options={HOST_TYPE_OPTIONS}
            onChange={(next) => (hostType = next as HostType)}
          />
        </div>
      </div>
    </div>

    {#if hostType === 'proxy'}
      <div class="gx-switch-group">
        <div class="gx-switch-row">
          <div>
            <p class="text-sm font-medium">Mode Load Balance</p>
            <p class="text-xs text-text-muted">Bagi trafik ke beberapa upstream dengan failover pasif.</p>
          </div>
          <Switch bind:checked={useLoadBalance} aria-label="Aktifkan Load Balance"><SwitchThumb /></Switch>
        </div>
      </div>

      {#if !useLoadBalance}
        <Field name="upstream" invalid={fieldErrors.upstream ? true : undefined}>
          <FieldLabel for="host-upstream" class="block text-sm font-medium">Upstream Tujuan</FieldLabel>
          <Input id="host-upstream" bind:value={upstream} placeholder="http://10.0.0.12:8080" class="gx-input mt-1 font-mono" />
          <FieldDescription class="mt-1 text-xs text-text-muted">
            Hanya http:// atau https:// sesuai kebijakan jaringan operator.
          </FieldDescription>
          <InlineError messages={fieldErrors.upstream ? [fieldErrors.upstream] : []} />
        </Field>
      {:else}
        <HostPoolFields bind:lbStrategy bind:lbTargets upstreamError={fieldErrors.upstream} />
      {/if}
    {:else if hostType === 'redirect'}
      <div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <div>
          <label for="redir-scheme" class="block text-sm font-medium">Skema</label>
          <div class="mt-1">
            <SelectField
              id="redir-scheme"
              value={redirectScheme}
              options={REDIRECT_SCHEME_OPTIONS}
              onChange={(next) => (redirectScheme = next as RedirectScheme)}
            />
          </div>
        </div>
        <div class="sm:col-span-2">
          <label for="redir-domain" class="block text-sm font-medium">Domain Tujuan</label>
          <input id="redir-domain" bind:value={redirectDomain} placeholder="target.example.com" class="gx-input mt-1 font-mono" />
        </div>
      </div>
      <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div>
          <label for="redir-code" class="block text-sm font-medium">Kode HTTP</label>
          <div class="mt-1">
            <SelectField
              id="redir-code"
              value={String(redirectCode)}
              options={REDIRECT_CODE_OPTIONS}
              onChange={(next) => (redirectCode = Number(next))}
            />
          </div>
        </div>
        <div class="gx-switch-group sm:self-end">
          <div class="gx-switch-row">
            <span class="text-sm font-medium">Pertahankan path</span>
            <Switch bind:checked={preservePath} aria-label="Pertahankan path & query"><SwitchThumb /></Switch>
          </div>
        </div>
      </div>
      <InlineError messages={fieldErrors.redirect ? [fieldErrors.redirect] : []} />
    {/if}

    <div class="grid grid-cols-1 gap-4 {hostType === 'proxy' ? 'sm:grid-cols-2' : ''}">
      {#if hostType === 'proxy'}
        <div>
          <label for="host-acl" class="block text-sm font-medium">Access List</label>
          <div class="mt-1">
            <SelectField id="host-acl" bind:value={accessList} options={aclOptions} />
          </div>
        </div>
      {/if}
      <div>
        <label for="host-certificate" class="block text-sm font-medium">Sertifikat TLS</label>
        <div class="mt-1">
          <SelectField id="host-certificate" bind:value={certificate} options={certOptions} />
        </div>
        <InlineError messages={fieldErrors.certificate ? [fieldErrors.certificate] : []} />
      </div>
    </div>

    <div class="gx-switch-group">
      <div class="gx-switch-row">
        <div>
          <p class="text-sm font-medium">Aktifkan Host</p>
          <p class="text-xs text-text-muted">Layani permintaan masuk ketika revisi diterapkan.</p>
        </div>
        <Switch bind:checked={enabled} aria-label="Aktifkan host"><SwitchThumb /></Switch>
      </div>
      {#if hostType === 'proxy'}
        <div class="gx-switch-row">
          <div>
            <p class="text-sm font-medium">WebSocket Upgrade</p>
            <p class="text-xs text-text-muted">Teruskan handshake Upgrade dan koneksi WebSocket.</p>
          </div>
          <Switch bind:checked={websockets} aria-label="WebSocket Upgrade"><SwitchThumb /></Switch>
        </div>
      {/if}
      <div class="gx-switch-row">
        <div>
          <p class="text-sm font-medium">Paksa HTTPS</p>
          <p class="text-xs text-text-muted">Alihkan otomatis seluruh trafik HTTP ke HTTPS.</p>
        </div>
        <Switch bind:checked={forceHttps} aria-label="Paksa HTTPS"><SwitchThumb /></Switch>
      </div>
      <div class="gx-switch-row">
        <div>
          <p class="text-sm font-medium">Blokir Eksploit</p>
          <p class="text-xs text-text-muted">Tolak pola traversal path dan permintaan mencurigakan.</p>
        </div>
        <Switch bind:checked={blockExploits} aria-label="Blokir pola eksploit"><SwitchThumb /></Switch>
      </div>
    </div>

    <div class="gx-dialog-footer">
      <button type="button" onclick={onClose} class="gx-btn-outline">Batal</button>
      <button type="submit" class="gx-btn-primary">
        {editing ? 'Perbarui draf' : 'Tambahkan ke draf'}
      </button>
    </div>
  </form>
</ModalShell>
