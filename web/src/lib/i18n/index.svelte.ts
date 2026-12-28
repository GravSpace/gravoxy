import { messages, type Locale, type TranslationKey } from './messages/index';

export type { Locale, TranslationKey };

export const LOCALE_STORAGE_KEY = 'gravoxy_locale';

export const LOCALE_OPTIONS: readonly { value: Locale; label: string; short: string }[] = [
  { value: 'id', label: 'Bahasa Indonesia', short: 'ID' },
  { value: 'en', label: 'English', short: 'EN' },
];

export function isLocale(raw: string | null | undefined): raw is Locale {
  return raw === 'id' || raw === 'en';
}

function readInitialLocale(): Locale {
  if (typeof window === 'undefined') return 'id';
  try {
    const stored = localStorage.getItem(LOCALE_STORAGE_KEY);
    if (isLocale(stored)) return stored;
  } catch {
    // Storage may be unavailable in restricted contexts.
  }
  return 'id';
}

function syncDocumentLocale(locale: Locale): void {
  if (typeof document === 'undefined') return;
  document.documentElement.lang = locale;
  const meta = document.querySelector('meta[name="description"]');
  if (meta instanceof HTMLMetaElement) {
    meta.content = messages[locale]['app.description'];
  }
}

const initialLocale = readInitialLocale();
let currentLocale = $state<Locale>(initialLocale);
syncDocumentLocale(initialLocale);

if (typeof window !== 'undefined') {
  window.addEventListener('storage', (event) => {
    if (event.key !== LOCALE_STORAGE_KEY) return;
    const next: Locale = isLocale(event.newValue) ? event.newValue : 'id';
    currentLocale = next;
    syncDocumentLocale(next);
  });
}

export function getLocale(): Locale {
  return currentLocale;
}

export function setLocale(next: Locale): void {
  currentLocale = next;
  syncDocumentLocale(next);
  try {
    localStorage.setItem(LOCALE_STORAGE_KEY, next);
  } catch {
    // Ignore storage persistence failure when blocked.
  }
}

export function intlLocale(): string {
  return currentLocale === 'en' ? 'en-US' : 'id-ID';
}

export function t(
  key: TranslationKey,
  vars?: Record<string, string | number>,
): string {
  const template = messages[currentLocale][key] ?? messages.id[key] ?? key;
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : match,
  );
}
