<script lang="ts">
  import * as api from './lib/api';
  import { RequestError } from './lib/api';
  import AppShell from './lib/AppShell.svelte';
  import LoginScreen from './lib/LoginScreen.svelte';
  import AccessListsScreen from './lib/access-lists/AccessListsScreen.svelte';
  import AnalyticsScreen from './lib/analytics/AnalyticsScreen.svelte';
  import CertificatesScreen from './lib/certificates/CertificatesScreen.svelte';
  import DashboardScreen from './lib/dashboard/DashboardScreen.svelte';
  import HostsScreen from './lib/hosts/HostsScreen.svelte';
  import AuditLogsScreen from './lib/logs/AuditLogsScreen.svelte';
  import RuntimeLogsScreen from './lib/logs/RuntimeLogsScreen.svelte';
  import SettingsScreen from './lib/settings/SettingsScreen.svelte';
  import type { Screen, SessionBody, StatusBody } from './lib/types';
  import ConnectionBanner from './lib/ui/ConnectionBanner.svelte';
  import Toaster from './lib/ui/Toaster.svelte';
  import { createThemeState } from './lib/ui/theme.svelte';
  import UsersScreen from './lib/users/UsersScreen.svelte';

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
  let signedOutNotice = $state(false);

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
          : 'Tidak dapat menghubungi panel admin.';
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
      signedOutNotice = true;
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
    Memeriksa sesi…
  </div>
{:else if session === null}
  {#if signedOutNotice}
    <div
      role="status"
      class="mx-auto mt-4 max-w-md rounded-control border border-status-warning bg-status-warning-bg px-4 py-2.5 text-center text-sm text-status-warning"
    >
      Sesi berakhir atau dicabut. Masuk kembali untuk melanjutkan.
    </div>
  {/if}
  <LoginScreen
    {status}
    theme={themeState.value}
    onThemeChange={(next) => themeState.set(next)}
    onSignedIn={(next) => {
      signedOutNotice = false;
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
      <ConnectionBanner {status} loadError={statusError} />

      {#if screen === 'dashboard'}
        <DashboardScreen {status} onNavigate={navigate} />
      {:else if screen === 'analytics'}
        <AnalyticsScreen />
      {:else if screen === 'hosts'}
        <HostsScreen {status} role={session.role} onRevisionChanged={refreshStatus} />
      {:else if screen === 'access-lists'}
        <AccessListsScreen role={session.role} />
      {:else if screen === 'certificates'}
        <CertificatesScreen role={session.role} />
      {:else if screen === 'users'}
        <UsersScreen currentUserId={session.user_id} role={session.role} />
      {:else if screen === 'audit'}
        <AuditLogsScreen
          servingRevision={status?.snapshot.serving_revision ?? null}
          role={session.role}
          onRevisionChanged={refreshStatus}
        />
      {:else if screen === 'logs'}
        <RuntimeLogsScreen />
      {:else if screen === 'settings'}
        <SettingsScreen
          role={session.role}
          theme={themeState.value}
          onThemeChange={(next) => themeState.set(next)}
        />
      {/if}
    </div>
  </AppShell>
{/if}

<Toaster />
