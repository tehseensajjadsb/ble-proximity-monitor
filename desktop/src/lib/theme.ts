export type Theme = 'day' | 'night';

/** The operator's saved choice, or else what the system uses. */
export function pickTheme(saved: string | null, systemIsDark: boolean): Theme {
  if (saved === 'day' || saved === 'night') return saved;
  return systemIsDark ? 'night' : 'day';
}
