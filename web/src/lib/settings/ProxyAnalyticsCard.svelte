<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import { t } from '../i18n/index.svelte';
  import type { AppSettings } from '../types';
  import SelectField from '../ui/SelectField.svelte';

  interface Props {
    settings: AppSettings;
    canEdit: boolean;
  }

  let { settings = $bindable(), canEdit }: Props = $props();

  const unknownHostOptions = $derived([
    { value: 'not_found', label: '404 Not Found' },
    { value: 'unavailable', label: '503 Service Unavailable' },
    { value: 'redirect', label: t('settings.unknownRedirect') },
  ]);
</script>

<section class="gx-bento-tile space-y-4">
  <div class="border-b border-hairline pb-3">
    <h2 class="text-[15px] font-medium text-text">{t('settings.proxyTitle')}</h2>
    <p class="mt-0.5 text-xs text-text-muted">{t('settings.proxySubtitle')}</p>
  </div>

  <div class="grid gap-4 sm:grid-cols-2">
    <div>
      <label for="set-unknown" class="block text-sm font-medium text-text">{t('settings.unknownAction')}</label>
      <div class="mt-1.5">
        <SelectField id="set-unknown" disabled={!canEdit} bind:value={settings.default_unknown_host} options={unknownHostOptions} />
      </div>
    </div>
    <Field>
      <FieldLabel for="set-retention" class="block text-sm font-medium text-text">{t('settings.retentionDays')}</FieldLabel>
      <input
        id="set-retention"
        type="number"
        min="1"
        max="365"
        disabled={!canEdit}
        bind:value={settings.log_retention_days}
        class="gx-input mt-1.5 tabular-nums disabled:opacity-60"
      />
    </Field>
  </div>

  {#if settings.default_unknown_host === 'redirect'}
    <Field>
      <FieldLabel for="set-redir-url" class="block text-sm font-medium text-text">{t('settings.defaultRedirUrl')}</FieldLabel>
      <Input
        id="set-redir-url"
        disabled={!canEdit}
        bind:value={settings.default_redirect_url}
        placeholder="https://example.com"
        class="gx-input mt-1.5 disabled:opacity-60"
      />
    </Field>
  {/if}

  <div class="gx-switch-group">
    <div class="gx-switch-row">
      <div>
        <p class="text-sm font-medium text-text">{t('settings.accessLogTitle')}</p>
        <p class="text-xs text-text-muted">{t('settings.accessLogDesc')}</p>
      </div>
      <Switch
        disabled={!canEdit}
        checked={settings.access_log_enabled}
        onCheckedChange={(v) => (settings.access_log_enabled = v)}
        aria-label={t('settings.accessLogTitle')}
      >
        <SwitchThumb />
      </Switch>
    </div>
    <div class="gx-switch-row">
      <div>
        <p class="text-sm font-medium text-text">{t('settings.anonIpTitle')}</p>
        <p class="text-xs text-text-muted">{t('settings.anonIpDesc')}</p>
      </div>
      <Switch
        disabled={!canEdit}
        checked={settings.anonymize_ip}
        onCheckedChange={(v) => (settings.anonymize_ip = v)}
        aria-label={t('settings.anonIpTitle')}
      >
        <SwitchThumb />
      </Switch>
    </div>
  </div>

  {#if !canEdit}
    <FieldDescription class="text-xs text-text-muted">{t('settings.adminOnly')}</FieldDescription>
  {/if}
</section>
