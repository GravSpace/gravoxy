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
  return new Intl.NumberFormat('id-ID').format(Math.max(0, n));
}

export function formatDelta(current: number, previous: number, windowLabel: string): string {
  if (previous <= 0) {
    return current > 0 ? `+${formatNumber(current)} baru (${windowLabel} lalu: 0)` : `Stabil vs ${windowLabel} lalu`;
  }
  const pct = Math.round(((current - previous) / previous) * 100);
  const sign = pct > 0 ? '+' : '';
  return `${sign}${pct}% vs ${windowLabel} lalu`;
}

export function formatBucketTick(epochSecs: number, bucketSecs: number): string {
  const d = new Date(epochSecs * 1000);
  if (bucketSecs >= 86_400) {
    return d.toLocaleDateString('id-ID', { day: '2-digit', month: 'short' });
  }
  return d.toLocaleTimeString('id-ID', { hour: '2-digit', minute: '2-digit' });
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
      return 'Proxied';
    case 'redirect':
      return 'Redirect';
    case 'blocked_acl':
      return 'ACL Ditolak';
    case 'blocked_exploit':
      return 'Exploit Diblokir';
    case 'unauthorized':
      return '401 Auth';
    case 'not_found':
      return '404 Host';
    case 'unknown_unavailable':
      return '503 Unknown';
    case 'ambiguous':
      return 'SNI/Host Salah';
    case 'upstream_error':
      return 'Upstream Error';
    case 'not_ready':
      return 'Belum Siap';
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
