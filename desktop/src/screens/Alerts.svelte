<script lang="ts">
  import { api, type Alert } from '../lib/api';
  import { localTime } from '../lib/format';
  import { app } from '../lib/refresh.svelte';

  const PAGE = 50;
  const labels = {
    conflict: '⚠ Conflict: two phones used one ID',
    blacklistedSeen: '⛔ Blacklisted phone heard',
  };
  let alerts = $state<Alert[]>([]);
  let shown = $state(PAGE);
  let more = $state(false);

  $effect(() => {
    void app.version;
    api.alerts(shown + 1, 0).then((list) => {
      more = list.length > shown;
      alerts = list.slice(0, shown);
    });
  });
</script>

<h1>Alerts</h1>
{#if alerts.length === 0}
  <p class="empty">No alerts.</p>
{:else}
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
  {#if more && shown < 450}<button onclick={() => (shown += PAGE)}>Show more</button>{/if}
{/if}
