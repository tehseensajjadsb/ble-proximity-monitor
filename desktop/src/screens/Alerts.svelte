<script lang="ts">
  import { api, type Alert } from '../lib/api';
  import { localTime } from '../lib/format';
  import { app, load } from '../lib/refresh.svelte';

  const PAGE = 50;
  const labels = {
    conflict: '⚠ Old conflict: two phones used one ID',
    blacklistedSeen: '⛔ Blacklisted phone heard',
    invalidSeen: '⚠ Invalid broadcasts using this ID',
  };
  let alerts = $state<Alert[]>([]);
  let offset = $state(0);
  let older = $state(false);

  $effect(() => {
    void app.version;
    // One extra row says whether there is an older page.
    load('alerts', api.alerts(PAGE + 1, offset), (list) => {
      older = list.length > PAGE;
      alerts = list.slice(0, PAGE);
    });
  });
</script>

<h1>Alerts</h1>
{#if alerts.length === 0}
  <p class="empty">No alerts.</p>
{:else}
  <div class="table">
    <table>
      <thead><tr><th>Time</th><th>What happened</th><th>User</th><th>ID</th></tr></thead>
      <tbody>
        {#each alerts as alert (alert.kind + alert.deviceId + alert.at)}
          <tr>
            <td>{localTime(alert.at)}</td>
            <td>{labels[alert.kind]}</td>
            <td>{alert.name}</td>
            <td><code>{alert.deviceId}</code></td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  <div class="filters">
    {#if offset > 0}<button onclick={() => (offset -= PAGE)}>Newer</button>{/if}
    {#if older}<button onclick={() => (offset += PAGE)}>Older</button>{/if}
  </div>
{/if}
