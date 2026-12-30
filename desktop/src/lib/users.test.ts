import { describe, expect, it } from 'vitest';
import type { Device, User } from './api';
import { matching, newestFirst } from './users';

const device = (id: string, createdAt: string): Device => ({
  id,
  createdAt,
  status: 'active',
  blacklistedAt: null,
  lastSeenAt: null,
});
const users: User[] = [
  { id: '1', name: 'Ana', devices: [device('aa11', '2026-01-01T00:00:00.000Z')] },
  { id: '2', name: 'Ben', devices: [] },
];

describe('the users tree', () => {
  it('finds by name or ID, ignoring case', () => {
    expect(matching(users, ' AN ')).toEqual([users[0]]);
    expect(matching(users, 'A1')).toEqual([users[0]]);
    expect(matching(users, '')).toEqual(users);
    expect(matching(users, 'zz')).toEqual([]);
  });

  it('lists the latest phone first', () => {
    const old = device('a', '2026-01-01T00:00:00.000Z');
    const latest = device('b', '2026-02-01T00:00:00.000Z');
    expect(newestFirst([old, latest])).toEqual([latest, old]);
  });
});
