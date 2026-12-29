// Shared clock and refresh counter. The backend says "changed" once a second.
export const app = $state({ version: 0, now: Date.now(), error: '' });

export function refresh() {
  app.version += 1;
  app.now = Date.now();
}

/** Runs a command and shows its message if it fails. */
export async function attempt(work: () => Promise<unknown>): Promise<boolean> {
  try {
    await work();
    app.error = '';
    refresh();
    return true;
  } catch (error) {
    app.error = String(error);
    return false;
  }
}
