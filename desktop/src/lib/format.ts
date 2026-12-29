// Display helpers. Stored times are UTC; only the screens use local time.

export function localTime(iso: string | null): string {
  if (!iso) return '-';
  return new Date(iso).toLocaleString(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}

/** Hours and minutes between two moments, never negative. */
export function duration(from: string, to: string | null, now: number): string {
  const end = to ? Date.parse(to) : now;
  const minutes = Math.max(0, Math.floor((end - Date.parse(from)) / 60_000));
  return `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}

/**
 * The UTC instant a local calendar day starts, `daysLater` days after the one
 * in `date` ("2026-12-30"). `null` if no date was chosen.
 */
export function localDayStart(date: string, daysLater = 0): string | null {
  const parts = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date);
  if (!parts) return null;
  const [, year, month, day] = parts.map(Number);
  return new Date(year, month - 1, day + daysLater).toISOString();
}

export function signal(rssi: number | null): string {
  return rssi === null ? '-' : `${rssi} dBm`;
}

export function secondsLeft(until: string, now: number): number {
  return Math.max(0, Math.ceil((Date.parse(until) - now) / 1000));
}
