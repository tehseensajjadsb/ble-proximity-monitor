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
  let offset = $state(0);
  let older = $state(false);

  $effect(() => {
    void app.version;
    load('users', api.users(), (list) => (users = list));
    // One extra row says whether there is an older page.
    const query = {
      userId: userId || null,
      from: localDayStart(from),
      to: localDayStart(to, 1),
      limit: PAGE + 1,
      offset,
    };
    load('visits', api.visits(query), (list) => {
      older = list.length > PAGE;
      visits = list.slice(0, PAGE);
    });
  });
</script>

<h1>History</h1>
<div class="filters">
  <label>User
    <select bind:value={userId} onchange={() => (offset = 0)}>
      <option value="">Everyone</option>
      {#each users as user (user.id)}<option value={user.id}>{user.name}</option>{/each}
    </select>
  </label>
  <label>From <input type="date" bind:value={from} onchange={() => (offset = 0)} /></label>
  <label>To <input type="date" bind:value={to} onchange={() => (offset = 0)} /></label>
</div>
{#if visits.length === 0}
  <p class="empty">No visits to show.</p>
{:else}
  <!-- A new page starts at its top. -->
  {#key offset}
  <div class="table pane">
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
  {/key}
{/if}
<!-- Outside the table, so a page emptied by newer data can still be left. -->
<div class="filters">
  {#if offset > 0}
    <button onclick={() => (offset = 0)}>Newest</button>
    <button onclick={() => (offset -= PAGE)}>Newer</button>
  {/if}
  {#if older}<button onclick={() => (offset += PAGE)}>Older</button>{/if}
</div>
