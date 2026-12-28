import { t } from '../i18n/index.svelte';
import type { ThemePreference } from '../types';

const STORAGE_KEY = 'gravoxy_theme';

function isThemePreference(raw: string | null): raw is ThemePreference {
  return raw === 'light' || raw === 'dark' || raw === 'system';
}

function readStoredTheme(): ThemePreference {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (isThemePreference(raw)) return raw;
  } catch {
    // Storage may be unavailable in restricted contexts.
  }
  return 'system';
}

function syncDocumentTheme(theme: ThemePreference): void {
  if (typeof document === 'undefined') return;
  document.documentElement.dataset.theme = theme;
  const meta = document.querySelector('meta[name="color-scheme"]');
  if (meta instanceof HTMLMetaElement) {
    meta.content = theme === 'system' ? 'light dark' : theme;
  }
}

export function applyTheme(theme: ThemePreference): void {
  syncDocumentTheme(theme);
  try {
    if (theme === 'system') {
      localStorage.removeItem(STORAGE_KEY);
    } else {
      localStorage.setItem(STORAGE_KEY, theme);
    }
  } catch {
    // Ignore persistence failure when storage is blocked.
  }
}

export function createThemeState() {
  const initial = readStoredTheme();
  let current = $state<ThemePreference>(initial);
  syncDocumentTheme(initial);

  if (typeof window !== 'undefined') {
    window.addEventListener('storage', (event) => {
      if (event.key !== STORAGE_KEY) return;
      const next = isThemePreference(event.newValue) ? event.newValue : 'system';
      current = next;
      syncDocumentTheme(next);
    });
  }

  return {
    get value(): ThemePreference {
      return current;
    },
    set(next: ThemePreference) {
      current = next;
      applyTheme(next);
    },
    label(theme: ThemePreference): string {
      if (theme === 'light') return t('theme.light');
      if (theme === 'dark') return t('theme.dark');
      return t('theme.system');
    },
  };
}
