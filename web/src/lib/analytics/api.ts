import { RequestError } from '../api';
import type { AccessEventsPage, AnalyticsFilterState, AnalyticsOverview } from './types';

function buildParams(
  filter: AnalyticsFilterState,
  extra: Record<string, string | number | undefined> = {},
): string {
  const qs = new URLSearchParams();
  qs.set('window', filter.window);
  for (const [k, v] of Object.entries(filter)) {
    if (k === 'window' || !v) continue;
    qs.set(k, String(v));
  }
  for (const [k, v] of Object.entries(extra)) {
    if (v === undefined || v === '') continue;
    qs.set(k, String(v));
  }
  return qs.toString();
}

async function getJson<T>(url: string): Promise<T> {
  const res = await fetch(url, { credentials: 'same-origin' });
  if (!res.ok) {
    let msg = `Permintaan analitik gagal (${res.status}).`;
    try {
      const body = (await res.json()) as { message?: string };
      if (body?.message) msg = body.message;
    } catch {
      // keep fallback message
    }
    throw new RequestError('internal', msg);
  }
  return (await res.json()) as T;
}

export function getAnalyticsOverview(filter: AnalyticsFilterState): Promise<AnalyticsOverview> {
  return getJson<AnalyticsOverview>(`/api/analytics/overview?${buildParams(filter)}`);
}

export function listAnalyticsEvents(
  filter: AnalyticsFilterState,
  limit = 50,
  offset = 0,
): Promise<AccessEventsPage> {
  return getJson<AccessEventsPage>(
    `/api/analytics/events?${buildParams(filter, { limit, offset })}`,
  );
}

export function exportAnalyticsUrl(
  filter: AnalyticsFilterState,
  format: 'csv' | 'json',
  limit = 2000,
): string {
  return `/api/analytics/export?${buildParams(filter, { format, limit })}`;
}
