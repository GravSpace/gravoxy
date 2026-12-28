<script lang="ts">
  import {
    Menu,
    MenuContent,
    MenuGroupLabel,
    MenuItem,
    MenuItemIndicator,
    MenuRadioGroup,
    MenuRadioItem,
    MenuSeparator,
    MenuTrigger,
  } from '@ui-sdk/svelte/menu';
  import { getLocale, isLocale, LOCALE_OPTIONS, setLocale, t } from '../i18n/index.svelte';
  import type { ThemePreference, UserRole } from '../types';
  import Icons from './Icons.svelte';

  interface Props {
    displayName: string;
    email: string;
    role: UserRole;
    theme: ThemePreference;
    onThemeChange: (next: ThemePreference) => void;
    onLogout: () => void;
  }

  let { displayName, email, role, theme, onThemeChange, onLogout }: Props = $props();

  const themeOptions = $derived<readonly {
    value: ThemePreference;
    label: string;
    icon: 'monitor' | 'sun' | 'moon';
  }[]>([
    { value: 'system', label: t('theme.system'), icon: 'monitor' },
    { value: 'light', label: t('theme.light'), icon: 'sun' },
    { value: 'dark', label: t('theme.dark'), icon: 'moon' },
  ]);

  const initials = $derived(
    displayName
      .trim()
      .split(/\s+/)
      .slice(0, 2)
      .map((p) => p[0]?.toUpperCase() ?? '')
      .join('') || 'G',
  );

  function roleLabel(value: UserRole): string {
    if (value === 'admin') return t('role.admin');
    if (value === 'operator') return t('role.operator');
    return t('role.viewer');
  }
</script>

<Menu
  onAction={(value) => {
    if (value === 'logout') onLogout();
  }}
>
  <MenuTrigger
    aria-label={t('profile.menuLabel', { name: displayName })}
    class="inline-flex min-h-11 shrink-0 cursor-pointer items-center gap-2 rounded-control border border-hairline bg-surface-raised px-2.5 text-left text-sm text-text transition-colors hover:border-border hover:bg-surface-inset data-[open]:border-border"
  >
    <span
      aria-hidden="true"
      class="inline-flex size-7 shrink-0 items-center justify-center rounded-[7px] border border-hairline bg-surface-inset font-mono text-xs font-medium text-text"
    >
      {initials}
    </span>
    <span class="hidden max-w-[9rem] truncate text-sm font-medium sm:inline">{displayName}</span>
    <Icons name="chevron-down" size={14} class="gx-menu-chevron text-text-muted" />
  </MenuTrigger>

  <MenuContent align="end" side="bottom" sideOffset={8} collisionPadding={16}>
    <div class="mb-1 rounded-[8px] border border-hairline bg-surface px-3 py-2.5">
      <div class="flex items-center justify-between gap-2">
        <span class="truncate text-sm font-medium text-text">{displayName}</span>
        <span class="gx-chip-mono shrink-0">{roleLabel(role)}</span>
      </div>
      <p class="mt-0.5 truncate font-mono text-xs text-text-muted" title={email}>{email}</p>
    </div>

    <MenuRadioGroup
      value={theme}
      onValueChange={(next) => {
        if (next === 'system' || next === 'light' || next === 'dark') {
          onThemeChange(next);
        }
      }}
    >
      <MenuGroupLabel>{t('profile.displayTheme')}</MenuGroupLabel>
      {#each themeOptions as opt (opt.value)}
        <MenuRadioItem value={opt.value} label={opt.label}>
          <span class="inline-flex items-center gap-2.5">
            <Icons name={opt.icon} size={15} class="text-text-muted" />
            <span>{opt.label}</span>
          </span>
          <MenuItemIndicator>
            <Icons name="check" size={15} />
          </MenuItemIndicator>
        </MenuRadioItem>
      {/each}
    </MenuRadioGroup>

    <MenuSeparator />

    <MenuRadioGroup
      value={getLocale()}
      onValueChange={(next) => {
        if (isLocale(next)) {
          setLocale(next);
        }
      }}
    >
      <MenuGroupLabel>{t('profile.language')}</MenuGroupLabel>
      {#each LOCALE_OPTIONS as opt (opt.value)}
        <MenuRadioItem value={opt.value} label={opt.label}>
          <span class="inline-flex items-center gap-2.5">
            <span class="font-mono text-[11px] text-text-muted">{opt.short}</span>
            <span>{opt.label}</span>
          </span>
          <MenuItemIndicator>
            <Icons name="check" size={15} />
          </MenuItemIndicator>
        </MenuRadioItem>
      {/each}
    </MenuRadioGroup>

    <MenuSeparator />

    <MenuItem value="logout" destructive class="gx-menu-danger">
      <span>{t('profile.logout')}</span>
      <Icons name="login" size={15} />
    </MenuItem>
  </MenuContent>
</Menu>
