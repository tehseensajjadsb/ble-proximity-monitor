<script lang="ts">
  import { listen } from '@tauri-apps/api/event';
  import { api, type DeviceStatus, type Registration, type User } from '../lib/api';
  import { localTime, secondsLeft } from '../lib/format';
  import Modal from '../lib/Modal.svelte';
  import { app, attempt, load } from '../lib/refresh.svelte';

  let { simulator, counterpart }: { simulator: boolean; counterpart: string } = $props();

  const labels: Record<DeviceStatus, string> = {
    pending: 'Waiting for the phone',
    active: 'Active',
    conflict: '⚠ Conflict',
    blacklisted: 'Blacklisted',
  };

  let users = $state<User[]>([]);
  let name = $state('');
  let registration = $state<Registration | null>(null);
  let message = $state('');
  let renaming = $state<{ id: string; name: string } | null>(null);
  let blocking = $state<User | null>(null);

  const live = (user: User) =>
    user.devices.find((d) => d.status === 'active' || d.status === 'conflict');
  const nameOf = (id: string) => users.find((u) => u.id === id)?.name ?? '';

  $effect(() => {
    void app.version;
    load('users', api.users(), (list) => (users = list));
  });

  $effect(() => {
    // A registration started before leaving this screen is still running.
    api.currentRegistration().then((current) => (registration = current));
    const stops = [
      listen<string>('registered', ({ payload }) => {
        if (registration?.userId === payload) {
          message = `${nameOf(payload)} is registered.`;
          registration = null;
        }
      }),
      listen<string>('registration-expired', ({ payload }) => {
        if (registration?.deviceId === payload) {
          message = 'The code expired. The previous phone, if any, still works.';
          registration = null;
        }
      }),
    ];
    return () => stops.forEach((stop) => stop.then((unlisten) => unlisten()));
  });

  async function register(userId: string) {
    message = '';
    await attempt(async () => (registration = await api.startRegistration(userId)));
  }

  async function add(event: SubmitEvent) {
    event.preventDefault();
    let id = '';
    if (await attempt(async () => (id = await api.addUser(name)))) {
      name = '';
      await register(id);
    }
  }

  async function cancel() {
    if (await attempt(api.cancelRegistration)) registration = null;
  }

  async function rename(event: SubmitEvent) {
    event.preventDefault();
    const change = renaming;
    if (change && (await attempt(() => api.renameUser(change.id, change.name)))) renaming = null;
  }

  async function block() {
    const user = blocking;
    blocking = null;
    if (user) await attempt(() => api.block(user.id));
  }
</script>

<h1>Users</h1>
<form class="filters" onsubmit={add}>
  <label>New user <input bind:value={name} placeholder="Name" required /></label>
  <button class="primary">Add and register</button>
</form>
{#if message}<p class="notice" role="status">{message}</p>{/if}
{#if users.length === 0}
  <p class="empty">No users yet.</p>
{/if}
{#each users as user (user.id)}
  <section class="card">
    <header>
      <h2>{user.name}</h2>
      {#if !live(user)}<span class="badge noPhone">– No phone</span>{/if}
      <span class="spacer"></span>
      <button onclick={() => (renaming = { id: user.id, name: user.name })}>Rename</button>
      <button onclick={() => register(user.id)}>Re-register</button>
      <button class="danger" disabled={!live(user)} onclick={() => (blocking = user)}>Block now</button>
    </header>
    {#if user.devices.length > 0}
      <div class="table">
        <table>
          <thead><tr><th>ID</th><th>Status</th><th>Created</th><th>Last seen</th><th>Blacklisted</th></tr></thead>
          <tbody>
            {#each user.devices as device (device.id)}
              <tr>
                <td><code>{device.id}</code></td>
                <td>{labels[device.status]}</td>
                <td>{localTime(device.createdAt)}</td>
                <td>{localTime(device.lastSeenAt)}</td>
                <td>{localTime(device.blacklistedAt)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>
{/each}

{#if registration}
  <Modal title={`Register ${nameOf(registration.userId)}`} onclose={cancel}>
    <p>Scan this code with the {counterpart} app on the phone.</p>
    <img class="qr" alt="Registration code" src={`data:image/svg+xml;utf8,${encodeURIComponent(registration.qrSvg)}`} />
    <p class="countdown">{secondsLeft(registration.expiresAt, app.now)} seconds left</p>
    {#if app.error}<p class="error" role="alert">{app.error}</p>{/if}
    <div class="actions">
      {#if simulator}
        <button onclick={() => registration && attempt(() => api.simAdd(registration!.deviceId))}>
          Scan with a simulated phone
        </button>
      {/if}
      <button onclick={cancel}>Cancel</button>
    </div>
  </Modal>
{/if}

{#if renaming}
  <Modal title="Rename user" onclose={() => (renaming = null)}>
    <form onsubmit={rename}>
      <label>Name <input bind:value={renaming.name} required /></label>
      {#if app.error}<p class="error" role="alert">{app.error}</p>{/if}
      <div class="actions">
        <button type="button" onclick={() => (renaming = null)}>Cancel</button>
        <button class="primary">Save</button>
      </div>
    </form>
  </Modal>
{/if}

{#if blocking}
  <Modal title={`Block ${blocking.name}'s phone?`} onclose={() => (blocking = null)}>
    <p>Its ID is blacklisted for good. The phone needs a new code to work again.</p>
    <div class="actions">
      <button onclick={() => (blocking = null)}>Cancel</button>
      <button class="danger solid" onclick={block}>Block now</button>
    </div>
  </Modal>
{/if}
