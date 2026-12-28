<script lang="ts">
  import { registerShortcut } from '@ui-sdk/core/shortcuts';
  import {
    Command,
    CommandEmpty,
    CommandGroup,
    CommandGroupLabel,
    CommandInput,
    CommandItem,
    CommandList,
    CommandSeparator,
  } from '@ui-sdk/svelte/command';
  import { Dialog, DialogBackdrop, DialogContent, DialogTitle } from '@ui-sdk/svelte/dialog';
  import type { Screen, ThemePreference, UserRole } from '../types';
  import type { IconName } from '../ui/iconsax-paths';
  import Icons from '../ui/Icons.svelte';

  interface Props {
    open: boolean;
    role: UserRole;
    theme: ThemePreference;
    onOpenChange: (open: boolean) => void;
    onNavigate: (screen: Screen) => void;
    onThemeChange: (theme: ThemePreference) => void;
    onRefreshStatus: () => void;
  }

  let {
    open = $bindable(),
    role,
    theme,
    onOpenChange,
    onNavigate,
    onThemeChange,
    onRefreshStatus,
  }: Props = $props();

  const navTargets: readonly { id: Screen; label: string; icon: IconName; adminOnly?: boolean }[] = [
    { id: 'dashboard', label: 'Dashboard', icon: 'dashboard' },
    { id: 'analytics', label: 'Analytics Trafik', icon: 'activity' },
    { id: 'hosts', label: 'Hosts & Streams', icon: 'hosts' },
    { id: 'access-lists', label: 'Access Lists', icon: 'lock' },
    { id: 'certificates', label: 'Certificates', icon: 'shield' },
    { id: 'users', label: 'Users', icon: 'users', adminOnly: true },
    { id: 'audit', label: 'Audit Logs & Revisi', icon: 'audit' },
    { id: 'logs', label: 'Logs Runtime', icon: 'terminal' },
    { id: 'settings', label: 'Settings', icon: 'settings' },
  ];

  const visibleNav = $derived(navTargets.filter((item) => !item.adminOnly || role === 'admin'));

  $effect(() => {
    const unregister = registerShortcut('mod+k', () => {
      onOpenChange(!open);
    });
    return unregister;
  });

  function runAction(value: string) {
    if (value.startsWith('nav:')) {
      onNavigate(value.slice(4) as Screen);
    } else if (value === 'theme:system' || value === 'theme:light' || value === 'theme:dark') {
      onThemeChange(value.slice(6) as ThemePreference);
    } else if (value === 'action:refresh') {
      onRefreshStatus();
    }
    onOpenChange(false);
  }
</script>

<Dialog {open} {onOpenChange}>
  <DialogBackdrop />
  <DialogContent class="gx-command-dialog">
    <DialogTitle class="sr-only">Palet perintah Gravoxy</DialogTitle>
    <Command onAction={runAction}>
      <div class="flex items-center gap-2.5 border-b border-hairline px-4">
        <Icons name="search" size={16} class="text-text-muted" />
        <CommandInput aria-label="Cari halaman atau tindakan" placeholder="Lompat ke halaman atau ubah tema…" />
        <kbd class="gx-kbd">ESC</kbd>
      </div>

      <CommandEmpty>Tidak ada perintah yang cocok.</CommandEmpty>

      <CommandList>
        <CommandGroup>
          <CommandGroupLabel>Navigasi</CommandGroupLabel>
          {#each visibleNav as item (item.id)}
            <CommandItem value="nav:{item.id}">
              <span class="inline-flex items-center gap-2.5">
                <Icons name={item.icon} size={16} class="text-text-muted" />
                <span>{item.label}</span>
              </span>
              <Icons name="arrow-right" size={14} class="text-text-muted" />
            </CommandItem>
          {/each}
        </CommandGroup>

        <CommandSeparator />

        <CommandGroup>
          <CommandGroupLabel>Tampilan & sistem</CommandGroupLabel>
          {#each [
            ['system', 'Tema: Ikuti sistem', 'monitor'],
            ['light', 'Tema: Terang', 'sun'],
            ['dark', 'Tema: Gelap', 'moon'],
          ] as const as [pref, label, icon] (pref)}
            <CommandItem value="theme:{pref}">
              <span class="inline-flex items-center gap-2.5">
                <Icons name={icon} size={16} class="text-text-muted" />
                <span>{label}</span>
              </span>
              {#if theme === pref}
                <Icons name="check" size={15} class="text-accent" />
              {/if}
            </CommandItem>
          {/each}
          <CommandItem value="action:refresh">
            <span class="inline-flex items-center gap-2.5">
              <Icons name="refresh" size={16} class="text-text-muted" />
              <span>Segarkan status snapshot</span>
            </span>
          </CommandItem>
        </CommandGroup>
      </CommandList>
    </Command>
  </DialogContent>
</Dialog>
