<script lang="ts">
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import { t } from '../i18n/index.svelte';
  import type { HostType } from '../types';

  interface Props {
    hostType: HostType;
    enabled: boolean;
    websockets: boolean;
    forceHttps: boolean;
    hsts: boolean;
    blockExploits: boolean;
  }

  let {
    hostType,
    enabled = $bindable(),
    websockets = $bindable(),
    forceHttps = $bindable(),
    hsts = $bindable(),
    blockExploits = $bindable(),
  }: Props = $props();
</script>

<div class="gx-switch-group">
  <div class="gx-switch-row">
    <div>
      <p class="text-[13px] font-medium text-text">{t('hosts.toggle.enabledTitle')}</p>
      <p class="text-xs text-text-muted">{t('hosts.toggle.enabledDesc')}</p>
    </div>
    <Switch bind:checked={enabled} aria-label={t('hosts.toggle.enabledTitle')}><SwitchThumb /></Switch>
  </div>
  {#if hostType === 'proxy'}
    <div class="gx-switch-row">
      <div>
        <p class="text-[13px] font-medium text-text">{t('hosts.toggle.wsTitle')}</p>
        <p class="text-xs text-text-muted">{t('hosts.toggle.wsDesc')}</p>
      </div>
      <Switch bind:checked={websockets} aria-label={t('hosts.toggle.wsTitle')}><SwitchThumb /></Switch>
    </div>
  {/if}
  <div class="gx-switch-row">
    <div>
      <p class="text-[13px] font-medium text-text">{t('hosts.toggle.forceHttpsTitle')}</p>
      <p class="text-xs text-text-muted">{t('hosts.toggle.forceHttpsDesc')}</p>
    </div>
    <Switch bind:checked={forceHttps} aria-label={t('hosts.toggle.forceHttpsTitle')}><SwitchThumb /></Switch>
  </div>
  {#if hostType === 'proxy'}
    <div class="gx-switch-row">
      <div>
        <p class="text-[13px] font-medium text-text">{t('hosts.toggle.hstsTitle')}</p>
        <p class="text-xs text-text-muted">{t('hosts.toggle.hstsDesc')}</p>
      </div>
      <Switch bind:checked={hsts} aria-label={t('hosts.toggle.hstsTitle')}><SwitchThumb /></Switch>
    </div>
  {/if}
  <div class="gx-switch-row">
    <div>
      <p class="text-[13px] font-medium text-text">{t('hosts.toggle.exploitsTitle')}</p>
      <p class="text-xs text-text-muted">{t('hosts.toggle.exploitsDesc')}</p>
    </div>
    <Switch bind:checked={blockExploits} aria-label={t('hosts.toggle.exploitsTitle')}><SwitchThumb /></Switch>
  </div>
</div>
