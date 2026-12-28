<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { Screen, StatusBody, UserRole } from '../types';
  import type { IconName } from '../ui/iconsax-paths';
  import BrandMark from '../ui/BrandMark.svelte';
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

  const groups = $derived<readonly NavGroup[]>([
    {
      label: t('nav.group.traffic'),
      items: [
        { id: 'dashboard', label: t('nav.dashboard'), icon: 'dashboard' },
        { id: 'hosts', label: t('nav.hosts'), icon: 'hosts' },
      ],
    },
    {
      label: t('nav.group.security'),
      items: [
        { id: 'access-lists', label: t('nav.accessLists'), icon: 'lock' },
        { id: 'certificates', label: t('nav.certificates'), icon: 'shield' },
      ],
    },
    {
      label: t('nav.group.observability'),
      items: [
        { id: 'analytics', label: t('nav.analytics'), icon: 'activity' },
        { id: 'audit', label: t('nav.audit'), icon: 'audit' },
        { id: 'logs', label: t('nav.logs'), icon: 'terminal' },
      ],
    },
    {
      label: t('nav.group.system'),
      items: [
        { id: 'users', label: t('nav.users'), icon: 'users', adminOnly: true },
        { id: 'settings', label: t('nav.settings'), icon: 'settings' },
      ],
    },
  ]);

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
  <div class="flex h-13 shrink-0 items-center justify-between border-b border-hairline px-4">
    <button
      type="button"
      onclick={() => onNavigate('dashboard')}
      class="inline-flex min-h-10 items-center gap-2.5 rounded-control px-0.5 text-left transition-opacity hover:opacity-85"
    >
      <BrandMark size={24} />
      <span class="text-sm font-semibold leading-none tracking-tight text-text">Gravoxy</span>
    </button>

    {#if status?.version}
      <span class="font-mono text-[11px] tabular-nums text-text-subtle">v{status.version}</span>
    {/if}
  </div>

  <nav
    id={navId}
    aria-label={t('shell.primaryNav')}
    class="flex-1 overflow-y-auto px-3 py-4"
  >
    <div class="space-y-6">
      {#each visibleGroups as group (group.label)}
        <div>
          <p class="px-2.5 pb-1.5 text-[11px] font-medium text-text-subtle">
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
                  class="flex min-h-11 w-full items-center gap-2.5 rounded-control px-2.5 text-left text-[13px] font-medium transition-colors duration-150 lg:min-h-[2.125rem] {active
                    ? 'bg-surface-inset text-text'
                    : 'text-text-muted hover:bg-surface-inset/50 hover:text-text'}"
                >
                  <Icons name={item.icon} size={15} class={active ? 'text-accent' : 'text-text-subtle'} />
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
    <div class="shrink-0 border-t border-hairline px-3 py-2.5">
      <button
        type="button"
        onclick={() => onNavigate('hosts')}
        class="flex min-h-9 w-full cursor-pointer items-center justify-between gap-2 rounded-control px-2.5 text-left text-xs transition-colors hover:bg-surface-inset/60"
      >
        <span class="inline-flex min-w-0 items-center gap-2">
          <span
            aria-hidden="true"
            class="size-1.5 shrink-0 rounded-full {status.snapshot.ready
              ? 'bg-status-success'
              : 'bg-status-warning'}"
          ></span>
          <span class="truncate font-medium text-text-muted">
            {status.snapshot.ready ? t('shell.snapshotActive') : t('shell.snapshotInactive')}
          </span>
        </span>
        <span class="shrink-0 font-mono text-[11px] tabular-nums text-text-subtle">
          {status.snapshot.serving_revision ? status.snapshot.serving_revision.slice(0, 8) : '—'}
        </span>
      </button>
    </div>
  {/if}
</div>
