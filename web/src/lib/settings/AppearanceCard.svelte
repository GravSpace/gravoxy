<script lang="ts">
  import { getLocale, isLocale, LOCALE_OPTIONS, setLocale, t } from '../i18n/index.svelte';
  import type { ThemePreference } from '../types';
  import SelectField from '../ui/SelectField.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';

  interface Props {
    theme: ThemePreference;
    onThemeChange: (next: ThemePreference) => void;
  }

  let { theme, onThemeChange }: Props = $props();

  const themeOptions = $derived([
    { value: 'system', label: t('settings.themeSystem') },
    { value: 'light', label: t('settings.themeLight') },
    { value: 'dark', label: t('settings.themeDark') },
  ]);

  const langOptions = LOCALE_OPTIONS.map((o) => ({ value: o.value, label: o.label }));
</script>

<section class="gx-bento-tile space-y-4">
  <div class="flex flex-wrap items-start justify-between gap-2 border-b border-hairline pb-3">
    <div>
      <h2 class="text-[15px] font-medium text-text">{t('settings.appearanceTitle')}</h2>
      <p class="mt-0.5 text-xs text-text-muted">{t('settings.appearanceSubtitle')}</p>
    </div>
    <StatusBadge tone="success" label={t('settings.autoApplyBadge')} />
  </div>

  <div class="grid gap-4 sm:grid-cols-2">
    <div>
      <label for="set-theme" class="block text-sm font-medium text-text">{t('settings.defaultTheme')}</label>
      <div class="mt-1.5">
        <SelectField
          id="set-theme"
          value={theme}
          options={themeOptions}
          onChange={(next) => onThemeChange(next as ThemePreference)}
        />
      </div>
    </div>
    <div>
      <label for="set-locale" class="block text-sm font-medium text-text">{t('settings.interfaceLang')}</label>
      <div class="mt-1.5">
        <SelectField
          id="set-locale"
          value={getLocale()}
          options={langOptions}
          onChange={(next) => {
            if (isLocale(next)) setLocale(next);
          }}
        />
      </div>
    </div>
  </div>
</section>
