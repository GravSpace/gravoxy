<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import { Tabs, TabsList, TabsPanel, TabsTab } from '@ui-sdk/svelte/tabs';
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import { RequestError } from '../api';
  import type {
    AccessListView,
    CertificateView,
    EnvPolicySummary,
    HostDraft,
    HostType,
    LbStrategy,
    RedirectScheme,
  } from '../types';
  import InlineError from '../ui/InlineError.svelte';
  import ModalShell from '../ui/ModalShell.svelte';
  import SelectField from '../ui/SelectField.svelte';
  import HostCustomConfigTab from './HostCustomConfigTab.svelte';
  import HostPoolFields from './HostPoolFields.svelte';
  import HostRedirectFields from './HostRedirectFields.svelte';
  import HostToggleSection from './HostToggleSection.svelte';
  import { t } from '../i18n/index.svelte';
  import { buildHostDraft, getHostTypeOptions, getUpstreamHint, validateHostForm } from './host-form';

  interface Props {
    open: boolean;
    editing: boolean;
    initial: HostDraft;
    certificates: CertificateView[];
    accessLists: AccessListView[];
    existingHostnames: string[];
    envPolicy?: EnvPolicySummary | null;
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
    envPolicy = null,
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
  let hsts = $state(false);
  let websockets = $state(false);
  let blockExploits = $state(false);
  let customConfig = $state('');
  let enabled = $state(true);
  let activeTab = $state('general');
  let fieldErrors = $state<Record<string, string>>({});
  let validating = $state(false);

  const hostTypeOptions = $derived(getHostTypeOptions());
  const aclOptions = $derived([
    { value: '', label: t('hosts.modal.aclPublic') },
    ...accessLists.map((acl) => ({ value: acl.id, label: acl.name })),
  ]);

  const certOptions = $derived([
    { value: '', label: t('hosts.modal.certNone') },
    ...certificates.map((cert) => ({
      value: cert.id,
      label: cert.label,
      description: cert.dns_names.join(', '),
    })),
  ]);

  const upstreamHint = $derived(
    hostType === 'proxy' && !useLoadBalance ? getUpstreamHint(upstream, envPolicy) : null,
  );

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
    hsts = Boolean(initial.hsts);
    websockets = initial.websockets;
    blockExploits = initial.block_exploits;
    customConfig = initial.custom_config ?? '';
    enabled = initial.enabled;
    activeTab = 'general';
    fieldErrors = {};
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    const formInput = {
      hostname, hostType, useLoadBalance, upstream, lbStrategy, lbTargets,
      redirectScheme, redirectDomain, redirectCode, preservePath,
      accessList, certificate, forceHttps, hsts, websockets, blockExploits,
      customConfig, enabled, existingHostnames,
    };
    const errors = validateHostForm(formInput);
    fieldErrors = errors;
    if (Object.keys(errors).length > 0) {
      if (errors.customConfig && Object.keys(errors).length === 1) activeTab = 'advanced';
      return;
    }
    const candidate = buildHostDraft(formInput);
    validating = true;
    try {
      await api.validateRevision({ hosts: [candidate], streams: [] });
      onSave(candidate);
      onClose();
    } catch (err) {
      const msg = err instanceof RequestError ? err.message : t('hosts.modal.validationFailed');
      if (msg.toLowerCase().includes('line ') || msg.toLowerCase().includes('custom config') || msg.toLowerCase().includes('directive') || msg.toLowerCase().includes('header')) {
        fieldErrors = { ...fieldErrors, customConfig: msg };
        activeTab = 'advanced';
      } else if (msg.toLowerCase().includes('upstream') || msg.toLowerCase().includes('port')) {
        fieldErrors = { ...fieldErrors, upstream: msg };
        activeTab = 'general';
      } else if (msg.toLowerCase().includes('certificate')) {
        fieldErrors = { ...fieldErrors, certificate: msg };
        activeTab = 'general';
      } else {
        fieldErrors = { ...fieldErrors, hostname: msg };
        activeTab = 'general';
      }
      toast.error(msg);
    } finally {
      validating = false;
    }
  }
</script>

<ModalShell
  bind:open
  icon="hosts"
  title={editing ? t('hosts.modal.editTitle') : t('hosts.modal.addTitle')}
  description={t('hosts.modal.desc')}
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  <form class="flex flex-col gap-5" onsubmit={submit} novalidate>
    <Tabs bind:value={activeTab}>
      {#if hostType === 'proxy'}
        <TabsList aria-label={t('hosts.modal.tabsAria')} class="mb-4">
          <TabsTab value="general">{t('hosts.modal.tabGeneral')}</TabsTab>
          <TabsTab value="advanced">{t('hosts.modal.tabAdvanced')}</TabsTab>
        </TabsList>
      {/if}

      <TabsPanel value="general" class="flex flex-col gap-4">
        <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <Field name="hostname" invalid={fieldErrors.hostname ? true : undefined}>
            <FieldLabel for="host-hostname" class="block text-[13px] font-medium">{t('hosts.modal.hostname')}</FieldLabel>
            <Input id="host-hostname" bind:value={hostname} placeholder="app.example.com" class="gx-input mt-1.5 font-mono" />
            <InlineError messages={fieldErrors.hostname ? [fieldErrors.hostname] : []} />
          </Field>

          <div>
            <label for="host-type" class="block text-[13px] font-medium">{t('hosts.modal.hostType')}</label>
            <div class="mt-1.5">
              <SelectField
                id="host-type"
                value={hostType}
                options={hostTypeOptions}
                onChange={(next) => {
                  hostType = next as HostType;
                  if (hostType !== 'proxy') activeTab = 'general';
                }}
              />
            </div>
          </div>
        </div>

        {#if hostType === 'proxy'}
          <div class="gx-switch-group">
            <div class="gx-switch-row">
              <div>
                <p class="text-[13px] font-medium text-text">{t('hosts.modal.lbTitle')}</p>
                <p class="text-xs text-text-muted">{t('hosts.modal.lbDesc')}</p>
              </div>
              <Switch bind:checked={useLoadBalance} aria-label={t('hosts.modal.lbAria')}><SwitchThumb /></Switch>
            </div>
          </div>

          {#if !useLoadBalance}
            <Field name="upstream" invalid={fieldErrors.upstream ? true : undefined}>
              <FieldLabel for="host-upstream" class="block text-[13px] font-medium">{t('hosts.modal.upstreamLabel')}</FieldLabel>
              <Input id="host-upstream" bind:value={upstream} placeholder="http://10.0.0.12:8080" class="gx-input mt-1.5 font-mono" />
              <FieldDescription class="mt-1.5 text-xs text-text-muted">
                {t('hosts.modal.upstreamHint')}
              </FieldDescription>
              {#if upstreamHint}
                <p class="gx-callout-warning mt-2">{upstreamHint}</p>
              {/if}
              <InlineError messages={fieldErrors.upstream ? [fieldErrors.upstream] : []} />
            </Field>
          {:else}
            <HostPoolFields bind:lbStrategy bind:lbTargets upstreamError={fieldErrors.upstream} />
          {/if}
        {:else if hostType === 'redirect'}
          <HostRedirectFields
            bind:redirectScheme
            bind:redirectDomain
            bind:redirectCode
            bind:preservePath
            error={fieldErrors.redirect}
          />
        {/if}

        <div class="grid grid-cols-1 gap-4 {hostType === 'proxy' ? 'sm:grid-cols-2' : ''}">
          {#if hostType === 'proxy'}
            <div>
              <label for="host-acl" class="block text-[13px] font-medium">{t('hosts.modal.aclLabel')}</label>
              <div class="mt-1.5">
                <SelectField id="host-acl" bind:value={accessList} options={aclOptions} />
              </div>
            </div>
          {/if}
          <div>
            <label for="host-certificate" class="block text-[13px] font-medium">{t('hosts.modal.certLabel')}</label>
            <div class="mt-1.5">
              <SelectField id="host-certificate" bind:value={certificate} options={certOptions} />
            </div>
            <InlineError messages={fieldErrors.certificate ? [fieldErrors.certificate] : []} />
          </div>
        </div>

        <HostToggleSection {hostType} bind:enabled bind:websockets bind:forceHttps bind:hsts bind:blockExploits />
      </TabsPanel>

      {#if hostType === 'proxy'}
        <TabsPanel value="advanced">
          <HostCustomConfigTab bind:customConfig error={fieldErrors.customConfig} />
        </TabsPanel>
      {/if}
    </Tabs>

    <div class="gx-dialog-footer">
      <button type="button" onclick={onClose} class="gx-btn-outline">{t('common.cancel')}</button>
      <button type="submit" disabled={validating} class="gx-btn-primary">
        {validating ? t('hosts.modal.validating') : editing ? t('hosts.modal.updateDraft') : t('hosts.modal.addDraft')}
      </button>
    </div>
  </form>
</ModalShell>
