// The Tauri commands, typed. Times are UTC in ISO 8601.
import { invoke } from '@tauri-apps/api/core';

export type UserState = 'present' | 'away' | 'clockWrong' | 'noPhone';
export type ScanState =
  | 'scanning'
  | 'bluetoothOff'
  | 'permissionMissing'
  | 'adapterError'
  | 'stopped';
export type DeviceStatus = 'pending' | 'active' | 'conflict' | 'blacklisted';

export interface LiveRow {
  userId: string;
  name: string;
  state: UserState;
  rssi: number | null;
  lastHeard: string | null;
}
export interface Device {
  id: string;
  status: DeviceStatus;
  createdAt: string;
  blacklistedAt: string | null;
  lastSeenAt: string | null;
}
export interface User {
  id: string;
  name: string;
  devices: Device[];
}
export interface Registration {
  userId: string;
  deviceId: string;
  qrSvg: string;
  expiresAt: string;
  /** Set once a phone has answered. */
  checkNumber: string | null;
}
export interface Visit {
  userId: string;
  name: string;
  entered: string;
  left: string | null;
  status: 'complete' | 'hereNow' | 'interrupted';
}
export interface VisitQuery {
  userId: string | null;
  from: string | null;
  to: string | null;
  limit: number;
  offset: number;
}
export interface Alert {
  kind: 'conflict' | 'blacklistedSeen' | 'invalidSeen';
  name: string;
  deviceId: string;
  at: string;
}
export interface Settings {
  enterRssi: number;
  enterSeconds: number;
  leaveRssi: number;
  leaveSeconds: number;
  deviceLimit: number;
}
export interface SimPhone {
  handle: string;
  deviceId: string;
  rssi: number;
  silent: boolean;
  wrongCode: boolean;
  clockWrong: boolean;
  copy: boolean;
  checkNumber: string | null;
  status: string | null;
}
export interface Sim {
  bluetoothOn: boolean;
  phones: SimPhone[];
}

export const api = {
  live: () => invoke<{ scan: ScanState; error: string | null; rows: LiveRow[] }>('get_live'),
  users: () => invoke<User[]>('list_users'),
  addUser: (name: string) => invoke<string>('add_user', { name }),
  renameUser: (userId: string, name: string) => invoke<void>('rename_user', { userId, name }),
  startRegistration: (userId: string) => invoke<Registration>('start_registration', { userId }),
  currentRegistration: () => invoke<Registration | null>('current_registration'),
  cancelRegistration: () => invoke<void>('cancel_registration'),
  /** **Matches**: both screens show the same number. */
  confirmRegistration: () => invoke<void>('confirm_registration'),
  block: (userId: string) => invoke<void>('block_user', { userId }),
  visits: (query: VisitQuery) => invoke<Visit[]>('get_visits', { query }),
  alerts: (limit: number, offset: number) => invoke<Alert[]>('get_alerts', { limit, offset }),
  settings: () => invoke<Settings>('get_settings'),
  saveSettings: (settings: Settings) => invoke<void>('set_settings', { settings }),
  hasSimulator: () => invoke<boolean>('has_simulator'),
  startupError: () => invoke<string | null>('startup_error'),
  sim: () => invoke<Sim>('sim_get'),
  simAdd: (deviceId: string) => invoke<void>('sim_add', { deviceId }),
  simUpdate: (phone: SimPhone, change: Partial<SimPhone>) => {
    const { handle, rssi, silent, wrongCode, clockWrong } = { ...phone, ...change };
    return invoke<void>('sim_update', { handle, rssi, silent, wrongCode, clockWrong });
  },
  simCopy: (handle: string) => invoke<void>('sim_copy', { handle }),
  simBluetooth: (on: boolean) => invoke<void>('sim_bluetooth', { on }),
};
