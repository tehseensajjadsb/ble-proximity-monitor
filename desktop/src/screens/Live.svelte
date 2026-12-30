<script lang="ts">
  import { api, type LiveRow, type UserState } from '../lib/api';
  import { localTime, signal } from '../lib/format';
  import { app, load } from '../lib/refresh.svelte';

  const labels: Record<UserState, string> = {
    present: '● Present',
    away: '○ Away',
    clockWrong: '⚠ Phone clock is wrong',
    noPhone: '– No phone',
  };
  let rows = $state<LiveRow[]>([]);

  $effect(() => {
    void app.version;
    load('live', api.live(), (live) => (rows = live.rows));
  });
</script>

<h1>Live</h1>
{#if rows.length === 0}
  <p class="empty">No users yet. Add one on the Users screen.</p>
{:else}
  <div class="table">
    <table>
      <thead><tr><th>Name</th><th>State</th><th>Signal</th><th>Last heard</th></tr></thead>
      <tbody>
        {#each rows as row (row.userId)}
          <tr class={row.state}>
            <td>{row.name}</td>
            <td><span class="badge {row.state}">{labels[row.state]}</span></td>
            <td class="number">{signal(row.rssi)}</td>
            <td>{localTime(row.lastHeard)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}
