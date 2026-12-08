import type { ThemePreference } from '../types';

function readStoredTheme(): ThemePreference {
  try {
    const raw = localStorage.getItem('gravoxy_theme');
    if (raw === 'light' || raw === 'dark' || raw === 'system') {
      return raw;
    }
  } catch {
    // Ignore storage errors in restricted contexts.
  }
  return 'system';
}

export function applyTheme(theme: ThemePreference): void {
  if (typeof document !== 'undefined') {
    document.documentElement.dataset.theme = theme;
  }
  try {
    localStorage.setItem('gravoxy_theme', theme);
  } catch {
    // Ignore storage errors.
  }
}

export function createThemeState() {
  let current = $state<ThemePreference>(readStoredTheme());

  return {
    get value(): ThemePreference {
      return current;
    },
    set(next: ThemePreference) {
      current = next;
      applyTheme(next);
    },
    label(theme: ThemePreference): string {
      if (theme === 'light') return 'Terang';
      if (theme === 'dark') return 'Gelap';
      return 'Sistem';
    },
  };
}
