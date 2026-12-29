import { describe, expect, it } from 'vitest';
import { app, attempt, clearErrors, load } from './refresh.svelte';

describe('load errors', () => {
  it('stay until that part loads again', async () => {
    let shown = 0;
    await load('live', Promise.reject('database is locked'), () => {});
    await load('users', Promise.resolve(1), () => {});
    expect(app.loadErrors).toEqual({ live: 'database is locked' });
    // A command that works says nothing about what failed to load.
    await attempt(async () => {});
    expect(app.loadErrors.live).toBe('database is locked');
    await load('live', Promise.resolve(2), (value) => (shown = value));
    expect(shown).toBe(2);
    expect(app.loadErrors).toEqual({});
  });

  it('are dropped with their screen', async () => {
    await load('alerts', Promise.reject('no'), () => {});
    clearErrors();
    expect(app.loadErrors).toEqual({});
  });
});
