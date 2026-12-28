import { intlLocale, t } from '../i18n/index.svelte';

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let val = bytes / 1024;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx += 1;
  }
  return `${val >= 100 ? Math.round(val) : val.toFixed(1)} ${units[idx]}`;
}

export function formatNumber(n: number): string {
  return new Intl.NumberFormat(intlLocale()).format(Math.max(0, n));
}

export function formatDelta(current: number, previous: number, windowLabel: string): string {
  if (previous <= 0) {
    return current > 0
      ? t('analytics.delta.new', { count: formatNumber(current), window: windowLabel })
      : t('analytics.delta.stable', { window: windowLabel });
  }
  const pct = Math.round(((current - previous) / previous) * 100);
  const sign = pct > 0 ? '+' : '';
  return t('analytics.delta.pct', { sign, pct, window: windowLabel });
}

export function formatBucketTick(epochSecs: number, bucketSecs: number): string {
  const d = new Date(epochSecs * 1000);
  if (bucketSecs >= 86_400) {
    return d.toLocaleDateString(intlLocale(), { day: '2-digit', month: 'short' });
  }
  return d.toLocaleTimeString(intlLocale(), { hour: '2-digit', minute: '2-digit' });
}

export function outcomeTone(outcome: string): 'success' | 'warning' | 'danger' | 'neutral' {
  if (outcome === 'proxied') return 'success';
  if (outcome === 'redirect' || outcome === 'not_found') return 'neutral';
  if (outcome === 'blocked_acl' || outcome === 'unauthorized') return 'warning';
  return 'danger';
}

export function outcomeLabel(outcome: string): string {
  switch (outcome) {
    case 'proxied':
      return t('analytics.outcome.proxied');
    case 'redirect':
      return t('analytics.outcome.redirect');
    case 'blocked_acl':
      return t('analytics.outcome.blocked_acl');
    case 'blocked_exploit':
      return t('analytics.outcome.blocked_exploit');
    case 'unauthorized':
      return t('analytics.outcome.unauthorized');
    case 'not_found':
      return t('analytics.outcome.not_found');
    case 'unknown_unavailable':
      return t('analytics.outcome.unknown_unavailable');
    case 'ambiguous':
      return t('analytics.outcome.ambiguous');
    case 'upstream_error':
      return t('analytics.outcome.upstream_error');
    case 'not_ready':
      return t('analytics.outcome.not_ready');
    default:
      return outcome;
  }
}

export function statusTone(status: number): 'success' | 'warning' | 'danger' | 'neutral' {
  if (status < 300) return 'success';
  if (status < 400) return 'neutral';
  if (status < 500) return 'warning';
  return 'danger';
}
