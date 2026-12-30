// What the Users tree shows.
import type { Device, User } from './api';

/** Users whose name, or one of whose IDs, contains what was typed. */
export function matching(users: User[], search: string): User[] {
  const wanted = search.trim().toLowerCase();
  if (!wanted) return users;
  return users.filter(
    (u) => u.name.toLowerCase().includes(wanted) || u.devices.some((d) => d.id.includes(wanted)),
  );
}

/** A user's phones, the latest first. The times are ISO 8601, so text order is time order. */
export function newestFirst(devices: Device[]): Device[] {
  return [...devices].sort((a, b) => b.createdAt.localeCompare(a.createdAt));
}
