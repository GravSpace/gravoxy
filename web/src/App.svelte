<script lang="ts">
  import * as api from './lib/api';
  import { RequestError } from './lib/api';
  import AppShell from './lib/AppShell.svelte';
  import LoginScreen from './lib/LoginScreen.svelte';
  import type { Screen, SessionBody, StatusBody } from './lib/types';
  import { toast } from '@ui-sdk/svelte/toast';
  import ConnectionBanner from './lib/ui/ConnectionBanner.svelte';
  import { t } from './lib/i18n/index.svelte';
  import Toaster from './lib/ui/Toaster.svelte';
  import { createThemeState } from './lib/ui/theme.svelte';

  const screenLoaders = {
    dashboard: () => import('./lib/dashboard/DashboardScreen.svelte'),
    analytics: () => import('./lib/analytics/AnalyticsScreen.svelte'),
    hosts: () => import('./lib/hosts/HostsScreen.svelte'),
    'access-lists': () => import('./lib/access-lists/AccessListsScreen.svelte'),
    certificates: () => import('./lib/certificates/CertificatesScreen.svelte'),
    users: () => import('./lib/users/UsersScreen.svelte'),
    audit: () => import('./lib/logs/AuditLogsScreen.svelte'),
    logs: () => import('./lib/logs/RuntimeLogsScreen.svelte'),
    settings: () => import('./lib/settings/SettingsScreen.svelte'),
  } as const;

  const SCREENS: readonly Screen[] = [
    'dashboard',
    'analytics',
    'hosts',
    'access-lists',
    'certificates',
    'users',
    'audit',
    'logs',
    'settings',
  ];

  function screenFromHash(): Screen {
    const raw = window.location.hash.replace(/^#\/?/, '') as Screen;
    return SCREENS.includes(raw) ? raw : 'dashboard';
  }

  const themeState = createThemeState();

  let status = $state<StatusBody | null>(null);
  let statusError = $state<string | null>(null);
  let session = $state<SessionBody | null>(null);
  let sessionReady = $state(false);
  let screen = $state<Screen>(typeof window !== 'undefined' ? screenFromHash() : 'dashboard');

  function navigate(next: Screen) {
    screen = next;
    const target = `#${next}`;
    if (window.location.hash !== target) {
      window.location.hash = target;
    }
  }

  async function refreshStatus() {
    try {
      status = await api.getStatus();
      statusError = null;
    } catch (error) {
      statusError =
        error instanceof RequestError
          ? error.message
          : t('app.adminUnreachable');
    }
  }

  async function restoreSession() {
    const existing = await api.getSession();
    if (existing) {
      session = existing;
      if (screen === 'users' && existing.role !== 'admin') {
        navigate('dashboard');
      }
    }
    sessionReady = true;
  }

  $effect(() => {
    void restoreSession();
    void refreshStatus();
    const timer = window.setInterval(refreshStatus, 10_000);
    const onHash = () => {
      screen = screenFromHash();
    };
    window.addEventListener('hashchange', onHash);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener('hashchange', onHash);
    };
  });

  $effect(() => {
    api.onSessionLost(() => {
      session = null;
      toast.warning(t('app.sessionExpiredTitle'), {
        description: t('app.sessionExpiredDesc'),
      });
    });
  });

  async function signOut() {
    await api.logout();
    session = null;
    navigate('dashboard');
    await refreshStatus();
  }
</script>

{#if !sessionReady}
  <div class="flex min-h-dvh items-center justify-center bg-surface text-sm text-text-muted" role="status">
    {t('app.checkingSession')}
  </div>
{:else if session === null}
  <LoginScreen
    {status}
    theme={themeState.value}
    onThemeChange={(next) => themeState.set(next)}
    onSignedIn={(next) => {
      session = next;
      navigate('dashboard');
      void refreshStatus();
    }}
    onRetryStatus={refreshStatus}
  />
{:else}
  <AppShell
    {screen}
    {status}
    displayName={session.display_name}
    email={session.email}
    role={session.role}
    theme={themeState.value}
    onThemeChange={(next) => themeState.set(next)}
    onNavigate={navigate}
    onRefreshStatus={refreshStatus}
    onLogout={signOut}
  >
    <div class="space-y-6">
      <ConnectionBanner {status} loadError={statusError} onRefresh={refreshStatus} />

      {#await screenLoaders[screen]()}
        <p class="text-sm text-text-muted" role="status">{t('app.loadingPage')}</p>
      {:then mod}
        {@const ScreenComp = mod.default as any}
        {#if screen === 'dashboard'}
          <ScreenComp {status} onNavigate={navigate} />
        {:else if screen === 'analytics'}
          <ScreenComp />
        {:else if screen === 'hosts'}
          <ScreenComp {status} role={session.role} onRevisionChanged={refreshStatus} />
        {:else if screen === 'access-lists' || screen === 'certificates'}
          <ScreenComp role={session.role} />
        {:else if screen === 'users'}
          <ScreenComp currentUserId={session.user_id} role={session.role} />
        {:else if screen === 'audit'}
          <ScreenComp
            servingRevision={status?.snapshot.serving_revision ?? null}
            role={session.role}
            onRevisionChanged={refreshStatus}
          />
        {:else if screen === 'logs'}
          <ScreenComp />
        {:else if screen === 'settings'}
          <ScreenComp
            role={session.role}
            theme={themeState.value}
            onThemeChange={(next: import('./lib/types').ThemePreference) => themeState.set(next)}
          />
        {/if}
      {/await}
    </div>
  </AppShell>
{/if}

<Toaster />
