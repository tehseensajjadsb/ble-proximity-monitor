<script lang="ts">
  import { listen } from '@tauri-apps/api/event';
  import branding from '../branding.json';
  import { api, type ScanState } from './lib/api';
  import { app, clearErrors, load, refresh } from './lib/refresh.svelte';
  import { theme, toggleTheme } from './lib/theme.svelte';
  import Alerts from './screens/Alerts.svelte';
  import History from './screens/History.svelte';
  import Live from './screens/Live.svelte';
  import Settings from './screens/Settings.svelte';
  import Simulator from './screens/Simulator.svelte';
  import Users from './screens/Users.svelte';

  const problems: Record<Exclude<ScanState, 'scanning'>, string> = {
    bluetoothOff: 'Bluetooth is off. Nothing is being logged.',
    permissionMissing: 'This app is not allowed to use Bluetooth. Nothing is being logged.',
    adapterError: 'The Bluetooth adapter has a problem. Nothing is being logged.',
    stopped: 'Scanning has stopped. Nothing is being logged.',
  };
  const screens = ['Live', 'History', 'Users', 'Alerts', 'Settings', 'Simulator'] as const;

  let screen = $state<(typeof screens)[number]>('Live');
  let scan = $state<ScanState>('scanning');
  let simulator = $state(false);
  let failure = $state<string | null>(null);
  /** Set when the app could not open its data. Nothing else works then. */
  let broken = $state<string | null>(null);
  api.startupError().then((message) => (broken = message));

  document.title = branding.appName;
  api.hasSimulator().then((has) => (simulator = has));

  $effect(() => {
    const stop = listen('changed', refresh);
    return () => void stop.then((unlisten) => unlisten());
  });

  $effect(() => {
    void app.version;
    load('status', api.live(), (live) => {
      scan = live.scan;
      failure = live.error;
    });
  });
</script>

{#if broken}
  <main>
    <p class="banner" role="alert">⚠ {branding.appName} could not start, so nothing is being logged: {broken}</p>
    <p>Fix the cause, for example by freeing disk space, then quit and open the app again.</p>
  </main>
{:else}
<header class="topbar">
  <div class="brand">
    <div>
      <strong>{branding.appName}</strong>
      <small>{branding.subtitle}</small>
    </div>
    <button class="theme" onclick={toggleTheme}>{theme.current === 'night' ? '☀ Day mode' : '☾ Night mode'}</button>
  </div>
  <nav>
    {#each screens as name (name)}
      {#if name !== 'Simulator' || simulator}
        <button aria-current={screen === name ? 'page' : undefined} onclick={() => ((screen = name), clearErrors())}>{name}</button>
      {/if}
    {/each}
  </nav>
</header>
<main>
  {#if scan !== 'scanning'}
    <p class="banner" role="alert">⚠ {problems[scan]}</p>
  {/if}
  {#if failure}
    <p class="banner" role="alert">⚠ Something went wrong and may not have been saved: {failure}</p>
  {/if}
  {#if app.error}<p class="error" role="alert">{app.error}</p>{/if}
  {#each [...new Set(Object.values(app.loadErrors))] as message (message)}
    <p class="error" role="alert">Could not load: {message}</p>
  {/each}
  {#if screen === 'Live'}<Live />
  {:else if screen === 'History'}<History />
  {:else if screen === 'Users'}<Users {simulator} counterpart={branding.counterpartName} />
  {:else if screen === 'Alerts'}<Alerts />
  {:else if screen === 'Settings'}<Settings />
  {:else}<Simulator />{/if}
</main>
{/if}
