<script lang="ts">
  import type { Snippet } from 'svelte';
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
    onLogout,
    children,
  }: Props = $props();

  let menuOpen = $state(false);

  const navItems: {
    id: Screen;
    label: string;
    icon: 'dashboard' | 'hosts' | 'lock' | 'shield' | 'users' | 'audit' | 'terminal' | 'settings';
    adminOnly?: boolean;
  }[] = [
    { id: 'dashboard', label: 'Dashboard', icon: 'dashboard' },
    { id: 'hosts', label: 'Hosts', icon: 'hosts' },
    { id: 'access-lists', label: 'Access Lists', icon: 'lock' },
    { id: 'certificates', label: 'Certificates', icon: 'shield' },
    { id: 'users', label: 'Users', icon: 'users', adminOnly: true },
    { id: 'audit', label: 'Audit Logs', icon: 'audit' },
    { id: 'logs', label: 'Logs', icon: 'terminal' },
    { id: 'settings', label: 'Settings', icon: 'settings' },
  ];

  const visibleNav = $derived(navItems.filter((item) => !item.adminOnly || role === 'admin'));

  function go(id: Screen) {
    menuOpen = false;
    onNavigate(id);
  }
</script>

<div class="min-h-dvh bg-chrome text-text">
  <a
    href="#main"
    class="sr-only focus:not-sr-only focus:fixed focus:left-4 focus:top-4 focus:z-50 focus:rounded-control focus:bg-accent focus:px-4 focus:py-2 focus:text-sm focus:font-medium focus:text-accent-text"
  >
    Lompat ke konten utama
  </a>

  <header class="bg-chrome text-chrome-text">
    <div class="mx-auto flex max-w-[1440px] flex-nowrap items-center justify-between gap-3 px-4 py-2.5 md:px-6">
      <div class="flex min-w-0 shrink-0 items-center gap-3">
        <button
          type="button"
          onclick={() => go('dashboard')}
          class="inline-flex min-h-11 items-center gap-2.5 rounded-control px-1.5 text-base font-semibold tracking-tight text-chrome-text transition-opacity hover:opacity-90"
        >
          <span
            aria-hidden="true"
            class="inline-flex size-7 items-center justify-center rounded-lg bg-[#2563eb] text-xs font-semibold text-white"
          >
            G
          </span>
          <span>Gravoxy</span>
        </button>

        <span aria-hidden="true" class="hidden h-4 w-px bg-chrome-border md:inline-block"></span>
        <span class="hidden text-xs font-medium text-chrome-muted md:inline">Edge Control Plane</span>
      </div>

      <div class="flex shrink-0 items-center gap-2">
        {#if status}
          <button
            type="button"
            onclick={() => go('hosts')}
            title="Status snapshot aktif"
            class="hidden min-h-11 items-center gap-2 whitespace-nowrap rounded-control border border-chrome-border bg-chrome-surface/90 px-3 text-xs font-medium text-chrome-text transition-colors hover:border-chrome-muted sm:inline-flex"
          >
            <span
              aria-hidden="true"
              class="size-2 shrink-0 rounded-full {status.snapshot.ready ? 'bg-[#4ade80]' : 'bg-[#facc15]'}"
            ></span>
            <span>{status.snapshot.ready ? 'Aktif' : 'Belum aktif'}</span>
          </button>
        {/if}

        <ProfileMenu
          {displayName}
          {email}
          {role}
          {theme}
          {onThemeChange}
          {onLogout}
        />

        <button
          type="button"
          class="inline-flex min-h-11 min-w-11 items-center justify-center rounded-control border border-chrome-border bg-chrome-surface px-3 text-sm font-medium text-chrome-text whitespace-nowrap lg:hidden"
          aria-expanded={menuOpen}
          aria-controls="primary-nav"
          onclick={() => (menuOpen = !menuOpen)}
        >
          {menuOpen ? 'Tutup' : 'Menu'}
        </button>
      </div>
    </div>

    <div class="border-t border-chrome-border/50">
      <div class="mx-auto max-w-[1440px] px-4 md:px-6">
        <nav
          id="primary-nav"
          aria-label="Navigasi utama"
          class="{menuOpen ? 'block py-2.5' : 'hidden'} lg:block lg:py-1.5"
        >
          <ul class="flex flex-col gap-1 lg:flex-row lg:items-center lg:gap-1">
            {#each visibleNav as item (item.id)}
              {@const active = screen === item.id}
              <li>
                <button
                  type="button"
                  onclick={() => go(item.id)}
                  aria-current={active ? 'page' : undefined}
                  class="relative inline-flex min-h-11 w-full items-center gap-2 whitespace-nowrap rounded-control px-3 text-left text-sm font-medium transition-colors duration-150 lg:w-auto {active
                    ? 'border border-chrome-border bg-chrome-surface text-chrome-text shadow-[inset_0_1px_0_rgba(255,255,255,0.08)]'
                    : 'border border-transparent text-chrome-muted hover:bg-chrome-surface/60 hover:text-chrome-text'}"
                >
                  <Icons name={item.icon} size={16} class={active ? 'text-chrome-accent' : ''} />
                  <span>{item.label}</span>
                </button>
              </li>
            {/each}
          </ul>

          {#if menuOpen && status}
            <div class="mt-2.5 border-t border-chrome-border/60 pt-2.5 sm:hidden">
              <button
                type="button"
                onclick={() => go('hosts')}
                class="inline-flex min-h-11 w-full items-center justify-between rounded-control border border-chrome-border bg-chrome-surface px-3 text-xs font-medium text-chrome-text"
              >
                <span>Status snapshot</span>
                <span class="inline-flex items-center gap-2">
                  <span
                    aria-hidden="true"
                    class="size-2 rounded-full {status.snapshot.ready ? 'bg-[#4ade80]' : 'bg-[#facc15]'}"
                  ></span>
                  <span>{status.snapshot.ready ? 'Aktif' : 'Belum aktif'}</span>
                </span>
              </button>
            </div>
          {/if}
        </nav>
      </div>
    </div>
  </header>

  <div class="mx-auto max-w-[1440px] px-2 pb-6 pt-1 md:px-4">
    <main
      id="main"
      class="min-h-[calc(100dvh-6.75rem)] rounded-[22px] border border-chrome-border/60 bg-surface px-4 py-6 text-text md:px-7 md:py-7"
    >
      {@render children()}
    </main>
  </div>
</div>
