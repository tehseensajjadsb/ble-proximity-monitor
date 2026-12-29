// Shared clock and refresh counter. The backend says "changed" once a second.
export const app = $state({
  version: 0,
  now: Date.now(),
  /** Why the last command failed. */
  error: '',
  /** Why each part of the screen could not be loaded, until it loads again. */
  loadErrors: {} as Record<string, string>,
});

export function refresh() {
  app.version += 1;
  app.now = Date.now();
}

/** For refreshes: shows why `what` could not be loaded, until it can be. */
export function load<T>(what: string, request: Promise<T>, use: (value: T) => void) {
  return request.then(
    (value) => {
      delete app.loadErrors[what];
      use(value);
    },
    (error) => {
      app.loadErrors[what] = String(error);
    },
  );
}

/** Forgets the errors of a screen that has been left. */
export function clearErrors() {
  app.error = '';
  app.loadErrors = {};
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
