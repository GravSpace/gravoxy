<script lang="ts">
  import type { Snippet } from 'svelte';
  import {
    Drawer,
    DrawerBackdrop,
    DrawerClose,
    DrawerContent,
    DrawerTitle,
    DrawerTrigger,
  } from '@ui-sdk/svelte/drawer';
  import { t } from './i18n/index.svelte';
  import CommandPalette from './shell/CommandPalette.svelte';
  import SidebarNav from './shell/SidebarNav.svelte';
  import type { Screen, StatusBody, ThemePreference, UserRole } from './types';
  import Icons from './ui/Icons.svelte';
  import ProfileMenu from './ui/ProfileMenu.svelte';

  interface Props {
    screen: Screen;
    status: StatusBody | null;
    displayName: string;
    email: string;
    role: UserRole;
    theme: ThemePreference;
    onThemeChange: (next: ThemePreference) => void;
    onNavigate: (screen: Screen) => void;
    onRefreshStatus: () => void;
    onLogout: () => void;
    children: Snippet;
  }

  let {
    screen,
    status,
    displayName,
    email,
    role,
    theme,
    onThemeChange,
    onNavigate,
    onRefreshStatus,
    onLogout,
    children,
  }: Props = $props();

  let drawerOpen = $state(false);
  let commandOpen = $state(false);

  const screenLabels = $derived<Record<Screen, { group: string; title: string }>>({
    dashboard: { group: t('nav.group.traffic'), title: t('nav.dashboard') },
    analytics: { group: t('nav.group.observability'), title: t('nav.analytics') },
    hosts: { group: t('nav.group.traffic'), title: t('nav.hostsTitle') },
    'access-lists': { group: t('nav.group.security'), title: t('nav.accessLists') },
    certificates: { group: t('nav.group.security'), title: t('nav.certificates') },
    audit: { group: t('nav.group.observability'), title: t('nav.auditTitle') },
    logs: { group: t('nav.group.observability'), title: t('nav.logsTitle') },
    users: { group: t('nav.group.system'), title: t('nav.users') },
    settings: { group: t('nav.group.system'), title: t('nav.settings') },
  });

  const currentCrumb = $derived(screenLabels[screen]);

  function handleNavigate(next: Screen) {
    drawerOpen = false;
    onNavigate(next);
  }
</script>

<div class="flex min-h-dvh bg-surface text-text">
  <a
    href="#main"
    class="sr-only focus:not-sr-only focus:fixed focus:left-4 focus:top-4 focus:z-50 focus:inline-flex focus:min-h-11 focus:items-center focus:rounded-control focus:bg-cta focus:px-4 focus:text-sm focus:font-medium focus:text-cta-text"
  >
    {t('shell.skipToMain')}
  </a>

  <aside class="sticky top-0 hidden h-dvh w-60 shrink-0 border-r border-hairline bg-sidebar lg:block">
    <SidebarNav {screen} {role} {status} navId="primary-nav" onNavigate={handleNavigate} />
  </aside>

  <div class="flex min-w-0 flex-1 flex-col">
    <header class="sticky top-0 z-30 flex h-13 shrink-0 items-center justify-between gap-3 border-b border-hairline bg-surface/85 px-4 backdrop-blur-md md:px-6">
      <div class="flex min-w-0 items-center gap-2.5">
        <div class="lg:hidden">
          <Drawer side="left" bind:open={drawerOpen} preventEdgeSwipe>
            <DrawerTrigger
              aria-label={t('shell.openNav')}
              class="inline-flex min-h-11 min-w-11 cursor-pointer items-center justify-center rounded-control border border-hairline bg-surface-raised text-text transition-colors hover:bg-surface-inset"
            >
              <Icons name="menu" size={18} />
            </DrawerTrigger>
            <DrawerBackdrop />
            <DrawerContent>
              <DrawerTitle class="sr-only">{t('shell.navTitle')}</DrawerTitle>
              <div class="relative flex h-full flex-col">
                <DrawerClose
                  aria-label={t('shell.closeNav')}
                  class="absolute right-2 top-1.5 z-10 inline-flex min-h-11 min-w-11 cursor-pointer items-center justify-center rounded-control text-text-muted transition-colors hover:bg-surface-inset hover:text-text"
                >
                  <Icons name="x" size={17} />
                </DrawerClose>
                <SidebarNav {screen} {role} {status} onNavigate={handleNavigate} />
              </div>
            </DrawerContent>
          </Drawer>
        </div>

        <div class="flex min-w-0 items-center gap-2 text-sm">
          <span class="hidden text-text-muted sm:inline">{currentCrumb.group}</span>
          <span aria-hidden="true" class="hidden text-text-muted sm:inline">/</span>
          <span class="truncate font-medium text-text">{currentCrumb.title}</span>
        </div>
      </div>

      <div class="flex shrink-0 items-center gap-2">
        <button
          type="button"
          onclick={() => (commandOpen = true)}
          aria-label={t('shell.openCommand')}
          class="hidden h-8 cursor-pointer items-center gap-4 rounded-control border border-hairline bg-surface-raised/70 px-2.5 text-xs text-text-muted transition-colors hover:border-border hover:bg-surface-raised hover:text-text md:inline-flex"
        >
          <span class="inline-flex items-center gap-2">
            <Icons name="search" size={14} />
            <span>{t('shell.searchPlaceholder')}</span>
          </span>
          <kbd class="gx-kbd">⌘K</kbd>
        </button>

        <ProfileMenu
          {displayName}
          {email}
          {role}
          {theme}
          {onThemeChange}
          {onLogout}
        />
      </div>
    </header>

    <main id="main" class="mx-auto w-full max-w-[1440px] flex-1 px-4 py-6 md:px-8 md:py-8">
      {@render children()}
    </main>
  </div>
</div>

<CommandPalette
  bind:open={commandOpen}
  {role}
  {theme}
  onOpenChange={(next) => (commandOpen = next)}
  onNavigate={handleNavigate}
  {onThemeChange}
  {onRefreshStatus}
/>
