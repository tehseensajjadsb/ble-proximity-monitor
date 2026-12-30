<script module lang="ts">
  import { SvelteSet } from 'svelte/reactivity';

  /** Which users are expanded. Kept while other screens are shown. */
  const open = new SvelteSet<string>();
</script>

<script lang="ts">
  import { listen } from '@tauri-apps/api/event';
  import { api, type DeviceStatus, type Registration, type User } from '../lib/api';
  import { localTime, secondsLeft } from '../lib/format';
  import Modal from '../lib/Modal.svelte';
  import { matching, newestFirst } from '../lib/users';
  import { app, attempt, load } from '../lib/refresh.svelte';

  let { simulator, counterpart }: { simulator: boolean; counterpart: string } = $props();

  const labels: Record<DeviceStatus, string> = {
    pending: 'Waiting for the phone',
    active: 'Active',
    conflict: '⚠ Conflict',
    blacklisted: 'Blacklisted',
  };

  let users = $state<User[]>([]);
  let search = $state('');
  let name = $state('');
  let registration = $state<Registration | null>(null);
  let message = $state('');
  let renaming = $state<{ id: string; name: string } | null>(null);
  let blocking = $state<User | null>(null);

  const live = (user: User) => user.devices.find((d) => d.status === 'active');
  const nameOf = (id: string) => users.find((u) => u.id === id)?.name ?? '';
  const found = $derived(matching(users, search));
  const toggle = (id: string) => (open.has(id) ? open.delete(id) : open.add(id));

  $effect(() => {
    void app.version;
    load('users', api.users(), (list) => (users = list));
  });

  $effect(() => {
    // A registration started before leaving this screen is still running.
    api.currentRegistration().then((current) => (registration = current));
    const stops = [
      // A phone has answered, so there is a number to show.
      listen('check-number', async () => (registration = await api.currentRegistration())),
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

  async function matches() {
    // The dialog closes when the desktop says the phone is registered.
    await attempt(api.confirmRegistration);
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
<div class="filters toolbar">
  <label>Find <input type="search" bind:value={search} placeholder="Name or ID" /></label>
  <button disabled={open.size === 0} onclick={() => open.clear()}>Collapse all</button>
  <small class="count">{found.length === users.length ? `${users.length} users` : `${found.length} of ${users.length} users`}</small>
  <form onsubmit={add}>
    <label>New user <input bind:value={name} placeholder="Name" required /></label>
    <button class="primary">Add and register</button>
  </form>
</div>
{#if message}<p class="notice" role="status">{message}</p>{/if}
{#if users.length === 0}
  <p class="empty">No users yet.</p>
{:else}
  <div class="tree pane">
    <ul>
      {#each found as user (user.id)}
        {const expanded = $derived(open.has(user.id))}
        <li>
          <div class={['row', { open: expanded }]}>
            <button class="toggle" aria-expanded={expanded} onclick={() => toggle(user.id)}>
              <span class="expander" aria-hidden="true">{expanded ? '−' : '+'}</span>
              <span class="name">{user.name}</span>
              {#if live(user)}
                <span class="badge present">● Active</span>
              {:else}
                <span class="badge noPhone">– No phone</span>
              {/if}
            </button>
            <span class="rowactions">
              <button onclick={() => register(user.id)}>Re-register</button>
              <button onclick={() => (renaming = { id: user.id, name: user.name })}>Rename</button>
              <button class="danger" disabled={!live(user)} onclick={() => (blocking = user)}>Block now</button>
            </span>
          </div>
          {#if expanded}
            <div class="history">
              {#if user.devices.length === 0}
                <p class="empty">No phone has been registered.</p>
              {:else}
                <table>
                  <thead><tr><th>ID</th><th>Status</th><th>Created</th><th>Last seen</th><th>Blacklisted</th></tr></thead>
                  <tbody>
                    {#each newestFirst(user.devices) as device (device.id)}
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
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  </div>
{/if}

{#if registration}
  <Modal title={`Register ${nameOf(registration.userId)}`} onclose={cancel}>
    {#if registration.checkNumber}
      <p>Compare this number with the one on the phone itself.</p>
      <p class="check">{registration.checkNumber}</p>
      <p class="countdown">{secondsLeft(registration.expiresAt, app.now)} seconds left</p>
      {#if app.error}<p class="error" role="alert">{app.error}</p>{/if}
      <!-- Does not match comes first, so that Enter cannot register by accident. -->
      <div class="actions">
        <button class="danger" onclick={cancel}>Does not match</button>
        <button class="primary" onclick={matches}>Matches</button>
      </div>
      <p><small>Does not match throws this code away. The phone then needs a new one.</small></p>
    {:else}
      <p>Scan this code with the {counterpart} app on the phone.</p>
      <img class="qr" alt="Registration code" src={`data:image/svg+xml;utf8,${encodeURIComponent(registration.qrSvg)}`} />
      <p class="countdown">{secondsLeft(registration.expiresAt, app.now)} seconds left</p>
      <p><small>If the phone shows a number and this screen does not, scan this code again.</small></p>
      {#if app.error}<p class="error" role="alert">{app.error}</p>{/if}
      <div class="actions">
        {#if simulator}
          <button onclick={() => registration && attempt(() => api.simAdd(registration!.deviceId))}>
            Scan with a simulated phone
          </button>
        {/if}
        <button onclick={cancel}>Cancel</button>
      </div>
    {/if}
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
