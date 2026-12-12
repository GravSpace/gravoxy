<script lang="ts">
  import type { Screen, StatusBody, UserRole } from '../types';
  import type { IconName } from '../ui/iconsax-paths';
  import Icons from '../ui/Icons.svelte';

  interface Props {
    screen: Screen;
    role: UserRole;
    status: StatusBody | null;
    navId?: string;
    onNavigate: (screen: Screen) => void;
  }

  let { screen, role, status, navId, onNavigate }: Props = $props();

  interface NavItem {
    id: Screen;
    label: string;
    icon: IconName;
    adminOnly?: boolean;
  }

  interface NavGroup {
    label: string;
    items: readonly NavItem[];
  }

  const groups: readonly NavGroup[] = [
    {
      label: 'Trafik & rute',
      items: [
        { id: 'dashboard', label: 'Dashboard', icon: 'dashboard' },
        { id: 'hosts', label: 'Hosts', icon: 'hosts' },
      ],
    },
    {
      label: 'Keamanan',
      items: [
        { id: 'access-lists', label: 'Access Lists', icon: 'lock' },
        { id: 'certificates', label: 'Certificates', icon: 'shield' },
      ],
    },
    {
      label: 'Observabilitas',
      items: [
        { id: 'audit', label: 'Audit Logs', icon: 'audit' },
        { id: 'logs', label: 'Logs', icon: 'terminal' },
      ],
    },
    {
      label: 'Sistem',
      items: [
        { id: 'users', label: 'Users', icon: 'users', adminOnly: true },
        { id: 'settings', label: 'Settings', icon: 'settings' },
      ],
    },
  ];

  const visibleGroups = $derived(
    groups
      .map((group) => ({
        ...group,
        items: group.items.filter((item) => !item.adminOnly || role === 'admin'),
      }))
      .filter((group) => group.items.length > 0),
  );
</script>

<div class="flex h-full flex-col">
  <div class="flex h-14 shrink-0 items-center justify-between border-b border-hairline px-4">
    <button
      type="button"
      onclick={() => onNavigate('dashboard')}
      class="inline-flex min-h-11 items-center gap-2.5 rounded-control px-1 text-left transition-opacity hover:opacity-85"
    >
      <span
        aria-hidden="true"
        class="inline-flex size-7 shrink-0 items-center justify-center rounded-[7px] bg-cta text-xs font-semibold text-cta-text"
      >
        G
      </span>
      <span class="flex flex-col">
        <span class="text-sm font-semibold leading-none tracking-tight text-text">Gravoxy</span>
        <span class="mt-0.5 text-[11px] leading-none text-text-muted">Control Plane</span>
      </span>
    </button>

    {#if status?.version}
      <span class="font-mono text-[11px] text-text-muted">v{status.version}</span>
    {/if}
  </div>

  <nav
    id={navId}
    aria-label="Navigasi utama"
    class="flex-1 overflow-y-auto px-3 py-4"
  >
    <div class="space-y-5">
      {#each visibleGroups as group (group.label)}
        <div>
          <p class="px-2.5 pb-1.5 text-xs font-medium text-text-muted">
            {group.label}
          </p>
          <ul class="space-y-0.5">
            {#each group.items as item (item.id)}
              {@const active = screen === item.id}
              <li>
                <button
                  type="button"
                  onclick={() => onNavigate(item.id)}
                  aria-current={active ? 'page' : undefined}
                  class="flex min-h-11 w-full items-center gap-2.5 rounded-control border px-2.5 text-left text-sm font-medium transition-colors duration-150 {active
                    ? 'border-hairline bg-surface-raised text-text shadow-[var(--token-card-shadow)]'
                    : 'border-transparent text-text-muted hover:bg-surface-inset hover:text-text'}"
                >
                  <Icons name={item.icon} size={16} class={active ? 'text-accent' : 'text-text-muted'} />
                  <span class="truncate">{item.label}</span>
                </button>
              </li>
            {/each}
          </ul>
        </div>
      {/each}
    </div>
  </nav>

  {#if status}
    <div class="shrink-0 border-t border-hairline p-3">
      <button
        type="button"
        onclick={() => onNavigate('hosts')}
        class="flex min-h-11 w-full items-center justify-between gap-2 rounded-control border border-hairline bg-surface-raised px-3 text-left text-xs transition-colors hover:border-border"
      >
        <span class="inline-flex min-w-0 items-center gap-2">
          <span
            aria-hidden="true"
            class="size-2 shrink-0 rounded-full {status.snapshot.ready
              ? 'bg-status-success'
              : 'bg-status-warning'}"
          ></span>
          <span class="truncate font-medium text-text">
            {status.snapshot.ready ? 'Snapshot aktif' : 'Belum aktif'}
          </span>
        </span>
        <span class="shrink-0 font-mono text-xs text-text-muted">
          {status.snapshot.serving_revision ? status.snapshot.serving_revision.slice(0, 8) : '—'}
        </span>
      </button>
    </div>
  {/if}
</div>
