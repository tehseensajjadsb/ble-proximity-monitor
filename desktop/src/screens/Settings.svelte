<script lang="ts">
  import { api, type LiveRow, type Settings } from '../lib/api';
  import { signal } from '../lib/format';
  import { app, attempt, load } from '../lib/refresh.svelte';

  const fields = [
    { key: 'enterRssi', label: 'Enter signal (dBm)', min: -100, max: -20 },
    { key: 'enterSeconds', label: 'Enter time (seconds)', min: 1, max: 60 },
    { key: 'leaveRssi', label: 'Leave signal (dBm)', min: -100, max: -20 },
    { key: 'leaveSeconds', label: 'Leave time (seconds)', min: 5, max: 3600 },
    { key: 'deviceLimit', label: 'Nearby devices kept in memory', min: 50, max: 5000 },
  ] as const;

  let form = $state<Settings | null>(null);
  let rows = $state<LiveRow[]>([]);
  let saved = $state(false);

  // Loaded once: refreshing must not overwrite what is being typed.
  api.settings().then((settings) => (form = settings));

  $effect(() => {
    void app.version;
    load('signal', api.live(), (live) => (rows = live.rows.filter((r) => r.state !== 'noPhone')));
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const values = form;
    saved = values !== null && (await attempt(() => api.saveSettings(values)));
  }
</script>

<h1>Settings</h1>
<div class="columns">
  {#if form}
    <form class="card" onsubmit={save} oninput={() => (saved = false)}>
      {#each fields as field (field.key)}
        <label class="field">{field.label}
          <input type="number" step="1" min={field.min} max={field.max} required bind:value={form[field.key]} />
          <small>{field.min} to {field.max}</small>
        </label>
      {/each}
      <p>The leave signal must be lower than the enter signal.</p>
      <p>
        Nearby devices means any Bluetooth device, not users. The list is emptied
        when it reaches this number, or every hour. A change to it applies after
        the app is restarted.
      </p>
      <button class="primary">Save</button>
      {#if saved}<span class="notice" role="status">Saved.</span>{/if}
    </form>
  {/if}
  <section class="card">
    <h2>Signal now</h2>
    <p>Signal strength, not distance.</p>
    {#if rows.length === 0}
      <p class="empty">No registered phones.</p>
    {:else}
      <table>
        <tbody>
          {#each rows as row (row.userId)}
            <tr><td>{row.name}</td><td class="number">{signal(row.rssi)}</td></tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </section>
</div>
