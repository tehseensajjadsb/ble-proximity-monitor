import { describe, expect, it } from 'vitest';
import { duration, localDayStart, secondsLeft, signal } from './format';

describe('format', () => {
  it('counts a visit that is still open up to now', () => {
    const entered = '2026-12-30T10:00:00.000Z';
    expect(duration(entered, '2026-12-30T11:05:59.000Z', 0)).toBe('1 h 5 min');
    expect(duration(entered, null, Date.parse('2026-12-30T10:02:00.000Z'))).toBe('0 h 2 min');
    expect(duration(entered, '2026-12-30T09:00:00.000Z', 0)).toBe('0 h 0 min');
  });

  it('turns a chosen date into local midnight', () => {
    expect(localDayStart('')).toBeNull();
    expect(localDayStart('2026-12-30')).toBe(new Date(2026, 11, 30).toISOString());
    // The day after the last day of a month and year.
    expect(localDayStart('2026-12-31', 1)).toBe(new Date(2027, 0, 1).toISOString());
  });

  it('shows signal in dBm and time left in whole seconds', () => {
    expect(signal(-63)).toBe('-63 dBm');
    expect(signal(null)).toBe('-');
    expect(secondsLeft('2026-12-30T10:02:00.000Z', Date.parse('2026-12-30T10:00:00.500Z'))).toBe(120);
    expect(secondsLeft('2026-12-30T10:00:00.000Z', Date.parse('2026-12-30T11:00:00.000Z'))).toBe(0);
  });
});
