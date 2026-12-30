import { describe, expect, it } from 'vitest';
import { pickTheme } from './theme';

describe('pickTheme', () => {
  it('follows the system until a choice is saved', () => {
    expect(pickTheme(null, true)).toBe('night');
    expect(pickTheme(null, false)).toBe('day');
    expect(pickTheme('purple', true)).toBe('night');
  });

  it('keeps the saved choice', () => {
    expect(pickTheme('day', true)).toBe('day');
    expect(pickTheme('night', false)).toBe('night');
  });
});
