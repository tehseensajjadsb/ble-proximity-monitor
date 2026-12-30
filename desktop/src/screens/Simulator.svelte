<script lang="ts">
  import { api, type Sim } from '../lib/api';
  import { app, attempt, load } from '../lib/refresh.svelte';

  let sim = $state<Sim | null>(null);

  $effect(() => {
    void app.version;
    load('simulator', api.sim(), (s) => (sim = s));
  });
</script>

<h1>Simulator</h1>
<p>Development builds only. To add a phone, start a registration and choose "Scan with a simulated phone".</p>
{#if sim}
  <p>
    <label><input type="checkbox" checked={sim.bluetoothOn} onchange={(e) => attempt(() => api.simBluetooth(e.currentTarget.checked))} /> Bluetooth on</label>
  </p>
  {#if sim.phones.length === 0}
    <p class="empty">No simulated phones. They are forgotten when the app closes.</p>
  {:else}
    <div class="table">
      <table>
        <thead><tr><th>ID</th><th>Instance</th><th>Signal (dBm)</th><th>Silent</th><th>Told</th><th></th></tr></thead>
        <tbody>
          {#each sim.phones as phone (phone.handle)}
            <tr>
              <td><code>{phone.deviceId}</code></td>
              <td><code>{phone.instanceId}</code></td>
              <td>
                <input type="range" min="-100" max="-20" value={phone.rssi} aria-label="Signal" onchange={(e) => attempt(() => api.simUpdate(phone.handle, Number(e.currentTarget.value), phone.silent))} />
                <span class="number">{phone.rssi}</span>
              </td>
              <td><input type="checkbox" aria-label="Silent" checked={phone.silent} onchange={(e) => attempt(() => api.simUpdate(phone.handle, phone.rssi, e.currentTarget.checked))} /></td>
              <td>{phone.status ?? '-'}</td>
              <td><button onclick={() => attempt(() => api.simDuplicate(phone.handle))}>Duplicate</button></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
{/if}
