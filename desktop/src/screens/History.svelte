<script lang="ts">
  import { api, type User, type Visit } from '../lib/api';
  import { duration, localDayStart, localTime } from '../lib/format';
  import { app, load } from '../lib/refresh.svelte';

  const PAGE = 50;
  const labels = { complete: 'Complete', hereNow: '● Here now', interrupted: '⚠ Interrupted' };

  let users = $state<User[]>([]);
  let visits = $state<Visit[]>([]);
  let userId = $state('');
  let from = $state('');
  let to = $state('');
  let shown = $state(PAGE);
  let more = $state(false);

  $effect(() => {
    void app.version;
    load('users', api.users(), (list) => (users = list));
    // One extra row says whether there is another page.
    const query = {
      userId: userId || null,
      from: localDayStart(from),
      to: localDayStart(to, 1),
      limit: shown + 1,
      offset: 0,
    };
    load('visits', api.visits(query), (list) => {
      more = list.length > shown;
      visits = list.slice(0, shown);
    });
  });
</script>

<h1>History</h1>
<div class="filters">
  <label>User
    <select bind:value={userId} onchange={() => (shown = PAGE)}>
      <option value="">Everyone</option>
      {#each users as user (user.id)}<option value={user.id}>{user.name}</option>{/each}
    </select>
  </label>
  <label>From <input type="date" bind:value={from} onchange={() => (shown = PAGE)} /></label>
  <label>To <input type="date" bind:value={to} onchange={() => (shown = PAGE)} /></label>
</div>
{#if visits.length === 0}
  <p class="empty">No visits to show.</p>
{:else}
  <div class="table">
    <table>
      <thead><tr><th>User</th><th>Entered</th><th>Left</th><th>Duration</th><th>Status</th></tr></thead>
      <tbody>
        {#each visits as visit (visit.userId + visit.entered)}
          <tr>
            <td>{visit.name}</td>
            <td>{localTime(visit.entered)}</td>
            <td>{localTime(visit.left)}</td>
            <td class="number">{duration(visit.entered, visit.left, app.now)}</td>
            <td>{labels[visit.status]}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  <!-- One request returns at most 500 rows, one of them the look-ahead. -->
  {#if more && shown < 450}
    <button onclick={() => (shown += PAGE)}>Show more</button>
  {:else if more}
    <p class="empty">Showing the newest {shown}. Choose dates to see older visits.</p>
  {/if}
{/if}
