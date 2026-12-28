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
  import { getLocale, LOCALE_OPTIONS, setLocale, t, type Locale } from '../i18n/index.svelte';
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

  const navTargets = $derived<readonly { id: Screen; label: string; icon: IconName; adminOnly?: boolean }[]>([
    { id: 'dashboard', label: t('nav.dashboard'), icon: 'dashboard' },
    { id: 'analytics', label: t('nav.analyticsLong'), icon: 'activity' },
    { id: 'hosts', label: t('nav.hostsTitle'), icon: 'hosts' },
    { id: 'access-lists', label: t('nav.accessLists'), icon: 'lock' },
    { id: 'certificates', label: t('nav.certificates'), icon: 'shield' },
    { id: 'users', label: t('nav.users'), icon: 'users', adminOnly: true },
    { id: 'audit', label: t('nav.auditTitle'), icon: 'audit' },
    { id: 'logs', label: t('nav.logsTitle'), icon: 'terminal' },
    { id: 'settings', label: t('nav.settings'), icon: 'settings' },
  ]);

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
    } else if (value === 'lang:id' || value === 'lang:en') {
      setLocale(value.slice(5) as Locale);
    } else if (value === 'action:refresh') {
      onRefreshStatus();
    }
    onOpenChange(false);
  }
</script>

<Dialog {open} {onOpenChange}>
  <DialogBackdrop />
  <DialogContent class="gx-command-dialog">
    <DialogTitle class="sr-only">{t('cmd.title')}</DialogTitle>
    <Command onAction={runAction}>
      <div class="flex items-center gap-2.5 border-b border-hairline px-4">
        <Icons name="search" size={16} class="text-text-muted" />
        <CommandInput aria-label={t('cmd.searchAria')} placeholder={t('cmd.placeholder')} />
        <kbd class="gx-kbd">ESC</kbd>
      </div>

      <CommandEmpty>{t('cmd.empty')}</CommandEmpty>

      <CommandList>
        <CommandGroup>
          <CommandGroupLabel>{t('cmd.groupNav')}</CommandGroupLabel>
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
          <CommandGroupLabel>{t('cmd.groupSystem')}</CommandGroupLabel>
          {#each [
            ['system', t('cmd.themeSystem'), 'monitor'],
            ['light', t('cmd.themeLight'), 'sun'],
            ['dark', t('cmd.themeDark'), 'moon'],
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
          {#each LOCALE_OPTIONS as opt (opt.value)}
            <CommandItem value="lang:{opt.value}">
              <span class="inline-flex items-center gap-2.5">
                <Icons name="global" size={16} class="text-text-muted" />
                <span>{opt.value === 'id' ? t('cmd.langId') : t('cmd.langEn')}</span>
              </span>
              {#if getLocale() === opt.value}
                <Icons name="check" size={15} class="text-accent" />
              {/if}
            </CommandItem>
          {/each}
          <CommandItem value="action:refresh">
            <span class="inline-flex items-center gap-2.5">
              <Icons name="refresh" size={16} class="text-text-muted" />
              <span>{t('cmd.refreshStatus')}</span>
            </span>
          </CommandItem>
        </CommandGroup>
      </CommandList>
    </Command>
  </DialogContent>
</Dialog>
