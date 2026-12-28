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

  const acmeDirOptions = $derived([
    { value: 'production', label: t('settings.acmeProd') },
    { value: 'staging', label: t('settings.acmeStaging') },
  ]);
</script>

<section class="gx-bento-tile space-y-4">
  <div class="border-b border-hairline pb-3">
    <h2 class="text-[15px] font-medium text-text">{t('settings.acmeTitle')}</h2>
    <p class="mt-0.5 text-xs text-text-muted">{t('settings.acmeSubtitle')}</p>
  </div>

  <div class="grid gap-4 sm:grid-cols-2">
    <div>
      <label for="set-acme-dir" class="block text-sm font-medium text-text">{t('settings.acmeDir')}</label>
      <div class="mt-1.5">
        <SelectField id="set-acme-dir" disabled={!canEdit} bind:value={settings.acme_directory} options={acmeDirOptions} />
      </div>
    </div>
    <Field>
      <FieldLabel for="set-renew-days" class="block text-sm font-medium text-text">{t('settings.renewDays')}</FieldLabel>
      <input
        id="set-renew-days"
        type="number"
        min="1"
        max="89"
        disabled={!canEdit}
        bind:value={settings.renew_days_before_expiry}
        class="gx-input mt-1.5 tabular-nums disabled:opacity-60"
      />
    </Field>
  </div>

  {#if settings.acme_directory === 'production'}
    <p class="gx-callout-note">{t('settings.acmeProdNote')}</p>
  {/if}

  <div class="grid gap-4 sm:grid-cols-2">
    <Field>
      <FieldLabel for="set-acme-email" class="block text-sm font-medium text-text">{t('settings.acmeEmail')}</FieldLabel>
      <Input
        id="set-acme-email"
        type="email"
        disabled={!canEdit}
        bind:value={settings.acme_email}
        placeholder="certs@example.com"
        class="gx-input mt-1.5 disabled:opacity-60"
      />
    </Field>
    <Field>
      <FieldLabel for="set-webhook-url" class="block text-sm font-medium text-text">{t('settings.webhookUrl')}</FieldLabel>
      <Input
        id="set-webhook-url"
        type="url"
        disabled={!canEdit}
        bind:value={settings.webhook_url}
        placeholder="https://hooks.example.com/gravoxy"
        class="gx-input mt-1.5 disabled:opacity-60"
      />
      <FieldDescription class="mt-1 text-xs text-text-muted">
        {t('settings.webhookDesc')}
      </FieldDescription>
    </Field>
  </div>

  <div class="gx-switch-group">
    <div class="gx-switch-row">
      <div>
        <p class="text-sm font-medium text-text">{t('settings.autoRenewTitle')}</p>
        <p class="text-xs text-text-muted">{t('settings.autoRenewDesc')}</p>
      </div>
      <Switch
        disabled={!canEdit}
        checked={settings.auto_renew_enabled}
        onCheckedChange={(v) => (settings.auto_renew_enabled = v)}
        aria-label={t('settings.autoRenewTitle')}
      >
        <SwitchThumb />
      </Switch>
    </div>
  </div>
</section>
