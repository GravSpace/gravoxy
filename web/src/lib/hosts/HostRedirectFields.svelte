<script lang="ts">
  import { Switch, SwitchThumb } from '@ui-sdk/svelte/switch';
  import type { RedirectScheme } from '../types';
  import InlineError from '../ui/InlineError.svelte';
  import SelectField from '../ui/SelectField.svelte';
  import { t } from '../i18n/index.svelte';
  import { getRedirectCodeOptions, REDIRECT_SCHEME_OPTIONS } from './host-form';

  interface Props {
    redirectScheme: RedirectScheme;
    redirectDomain: string;
    redirectCode: number;
    preservePath: boolean;
    error?: string;
  }

  let {
    redirectScheme = $bindable(),
    redirectDomain = $bindable(),
    redirectCode = $bindable(),
    preservePath = $bindable(),
    error,
  }: Props = $props();
  const redirectCodeOptions = $derived(getRedirectCodeOptions());
</script>

<div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
  <div>
    <label for="redir-scheme" class="block text-[13px] font-medium text-text">{t('hosts.redirect.scheme')}</label>
    <div class="mt-1.5">
      <SelectField
        id="redir-scheme"
        value={redirectScheme}
        options={REDIRECT_SCHEME_OPTIONS}
        onChange={(next) => (redirectScheme = next as RedirectScheme)}
      />
    </div>
  </div>
  <div class="sm:col-span-2">
    <label for="redir-domain" class="block text-[13px] font-medium text-text">{t('hosts.redirect.domain')}</label>
    <input
      id="redir-domain"
      bind:value={redirectDomain}
      placeholder="target.example.com"
      class="gx-input mt-1.5 font-mono"
    />
  </div>
</div>

<div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
  <div>
    <label for="redir-code" class="block text-[13px] font-medium text-text">{t('hosts.redirect.code')}</label>
    <div class="mt-1.5">
      <SelectField
        id="redir-code"
        value={String(redirectCode)}
        options={redirectCodeOptions}
        onChange={(next) => (redirectCode = Number(next))}
      />
    </div>
  </div>
  <div class="gx-switch-group sm:self-end">
    <div class="gx-switch-row py-2">
      <span class="text-[13px] font-medium text-text">{t('hosts.redirect.preservePath')}</span>
      <Switch bind:checked={preservePath} aria-label={t('hosts.redirect.preservePathAria')}>
        <SwitchThumb />
      </Switch>
    </div>
  </div>
</div>

<InlineError messages={error ? [error] : []} />
