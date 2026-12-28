<script lang="ts">
  import { Tabs, TabsList, TabsPanel, TabsTab } from '@ui-sdk/svelte/tabs';
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import { t } from '../i18n/index.svelte';
  import type { AppSettings, EnvPolicySummary, ThemePreference, UserRole } from '../types';
  import InlineError from '../ui/InlineError.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import AccountSecurityCard from './AccountSecurityCard.svelte';
  import AcmeSettingsCard from './AcmeSettingsCard.svelte';
  import AppearanceCard from './AppearanceCard.svelte';
  import BackupCard from './BackupCard.svelte';
  import BootstrapTokenCard from './BootstrapTokenCard.svelte';
  import EnvPolicyCard from './EnvPolicyCard.svelte';
  import NetworkPolicyCard from './NetworkPolicyCard.svelte';
  import ProxyAnalyticsCard from './ProxyAnalyticsCard.svelte';
  import SettingsSaveBar from './SettingsSaveBar.svelte';

  type SettingsTab = 'general' | 'acme' | 'network' | 'account';

  interface Props {
    role: UserRole;
    theme: ThemePreference;
    onThemeChange: (next: ThemePreference) => void;
  }

  let { role, theme, onThemeChange }: Props = $props();

  let tab = $state<SettingsTab>('general');
  let settings = $state<AppSettings | null>(null);
  let savedSnapshot = $state<AppSettings | null>(null);
  let envPolicy = $state<EnvPolicySummary | null>(null);
  let loading = $state(true);
  let saving = $state(false);
  let error = $state<string | null>(null);

  const canEdit = $derived(role === 'admin');
  const showNetworkTab = $derived(envPolicy !== null);

  const acmeDirty = $derived(
    settings !== null &&
      savedSnapshot !== null &&
      (settings.acme_directory !== savedSnapshot.acme_directory ||
        settings.renew_days_before_expiry !== savedSnapshot.renew_days_before_expiry ||
        settings.acme_email !== savedSnapshot.acme_email ||
        settings.webhook_url !== savedSnapshot.webhook_url ||
        settings.auto_renew_enabled !== savedSnapshot.auto_renew_enabled),
  );

  const proxyDirty = $derived(
    settings !== null &&
      savedSnapshot !== null &&
      (settings.default_unknown_host !== savedSnapshot.default_unknown_host ||
        settings.default_redirect_url !== savedSnapshot.default_redirect_url ||
        settings.log_retention_days !== savedSnapshot.log_retention_days ||
        settings.access_log_enabled !== savedSnapshot.access_log_enabled ||
        settings.anonymize_ip !== savedSnapshot.anonymize_ip),
  );

  const settingsDirty = $derived(acmeDirty || proxyDirty);

  function cloneSettings(src: AppSettings): AppSettings {
    return { ...src };
  }

  async function load() {
    loading = true;
    error = null;
    try {
      const res = await api.getSettings();
      settings = cloneSettings(res.settings);
      savedSnapshot = cloneSettings(res.settings);
      envPolicy = res.env_policy;
      if (!res.env_policy && tab === 'network') {
        tab = 'general';
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : t('settings.loadError');
      error = msg;
      toast.error(msg);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void load();
  });

  function discardSettings() {
    if (!savedSnapshot) return;
    settings = cloneSettings(savedSnapshot);
  }

  async function save() {
    if (!settings || !canEdit || saving) return;
    saving = true;
    error = null;
    try {
      const res = await api.updateSettings(settings);
      settings = cloneSettings(res.settings);
      savedSnapshot = cloneSettings(res.settings);
      onThemeChange(settings.default_theme);
      toast.success(t('settings.savedToast'));
    } catch (err) {
      toast.error(err instanceof Error ? err.message : t('settings.saveError'));
    } finally {
      saving = false;
    }
  }

  function handleThemeChange(next: ThemePreference) {
    onThemeChange(next);
    if (settings) settings.default_theme = next;
  }
</script>

<section class="gx-enter space-y-5">
  <PageHeader title={t('settings.title')} subtitle={t('settings.subtitle')} />

  <InlineError messages={error ? [error] : []} />

  {#if loading || !settings}
    <p class="text-sm text-text-muted" role="status">{t('settings.loading')}</p>
  {:else}
    {#if envPolicy}
      <EnvPolicyCard {envPolicy} onOpenNetwork={() => (tab = 'network')} />
    {/if}

    <Tabs
      value={tab}
      onValueChange={(next) => {
        if (next === 'general' || next === 'acme' || next === 'network' || next === 'account') {
          tab = next;
        }
      }}
      class="space-y-4"
    >
      <div class="overflow-x-auto pb-0.5">
        <TabsList aria-label={t('settings.tabsAria')}>
          <TabsTab value="general">
            <span>{t('settings.tabGeneral')}</span>
            {#if proxyDirty && canEdit}
              <span class="ml-1.5 h-1.5 w-1.5 rounded-full bg-status-warning" aria-label={t('settings.unsavedDotAria')}></span>
            {/if}
          </TabsTab>
          <TabsTab value="acme">
            <span>{t('settings.tabAcme')}</span>
            {#if acmeDirty && canEdit}
              <span class="ml-1.5 h-1.5 w-1.5 rounded-full bg-status-warning" aria-label={t('settings.unsavedDotAria')}></span>
            {/if}
          </TabsTab>
          {#if showNetworkTab}
            <TabsTab value="network">{t('settings.tabNetwork')}</TabsTab>
          {/if}
          <TabsTab value="account">{t('settings.tabAccount')}</TabsTab>
        </TabsList>
      </div>

      <TabsPanel value="general" class="space-y-4">
        <AppearanceCard {theme} onThemeChange={handleThemeChange} />
        <ProxyAnalyticsCard bind:settings {canEdit} />
      </TabsPanel>

      <TabsPanel value="acme" class="space-y-4">
        <AcmeSettingsCard bind:settings {canEdit} />
      </TabsPanel>

      {#if envPolicy}
        <TabsPanel value="network" class="space-y-4">
          <NetworkPolicyCard {envPolicy} {canEdit} onUpdated={(next) => { envPolicy = next; }} />
        </TabsPanel>
      {/if}

      <TabsPanel value="account">
        <div class="gx-bento">
          <div class="gx-bento-span-6">
            <AccountSecurityCard />
          </div>
          <div class="gx-bento-span-6 flex flex-col gap-4">
            <BackupCard {canEdit} onRestored={load} />
            <BootstrapTokenCard {canEdit} configured={envPolicy?.bootstrap_token_configured ?? false} />
          </div>
        </div>
      </TabsPanel>
    </Tabs>

    {#if settingsDirty && canEdit && (tab === 'general' || tab === 'acme')}
      <SettingsSaveBar {saving} onDiscard={discardSettings} onSave={save} />
    {/if}
  {/if}
</section>
