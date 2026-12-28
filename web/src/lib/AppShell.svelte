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

  const screenLabels: Record<Screen, { group: string; title: string }> = {
    dashboard: { group: 'Trafik & rute', title: 'Dashboard' },
    analytics: { group: 'Observabilitas', title: 'Analytics' },
    hosts: { group: 'Trafik & rute', title: 'Hosts & Streams' },
    'access-lists': { group: 'Keamanan', title: 'Access Lists' },
    certificates: { group: 'Keamanan', title: 'Certificates' },
    audit: { group: 'Observabilitas', title: 'Audit Logs & Revisi' },
    logs: { group: 'Observabilitas', title: 'Logs Runtime' },
    users: { group: 'Sistem', title: 'Users' },
    settings: { group: 'Sistem', title: 'Settings' },
  };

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
    Lompat ke konten utama
  </a>

  <aside class="sticky top-0 hidden h-dvh w-60 shrink-0 border-r border-hairline bg-sidebar lg:block">
    <SidebarNav {screen} {role} {status} navId="primary-nav" onNavigate={handleNavigate} />
  </aside>

  <div class="flex min-w-0 flex-1 flex-col">
    <header class="sticky top-0 z-30 flex h-14 shrink-0 items-center justify-between gap-3 border-b border-hairline bg-surface-raised px-4 md:px-6">
      <div class="flex min-w-0 items-center gap-2.5">
        <div class="lg:hidden">
          <Drawer side="left" bind:open={drawerOpen} preventEdgeSwipe>
            <DrawerTrigger
              aria-label="Buka navigasi"
              class="inline-flex min-h-11 min-w-11 cursor-pointer items-center justify-center rounded-control border border-hairline bg-surface-raised text-text transition-colors hover:bg-surface-inset"
            >
              <Icons name="menu" size={18} />
            </DrawerTrigger>
            <DrawerBackdrop />
            <DrawerContent>
              <DrawerTitle class="sr-only">Navigasi Gravoxy</DrawerTitle>
              <div class="relative flex h-full flex-col">
                <DrawerClose
                  aria-label="Tutup navigasi"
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
          aria-label="Buka palet perintah"
          class="hidden min-h-11 cursor-pointer items-center gap-3 rounded-control border border-hairline bg-surface px-3 text-xs text-text-muted transition-colors hover:border-border hover:text-text md:inline-flex"
        >
          <span class="inline-flex items-center gap-2">
            <Icons name="search" size={14} />
            <span>Lompat cepat…</span>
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
