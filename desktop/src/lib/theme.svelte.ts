// Day or night. Follows the system until the operator chooses, then remembers.
import { getCurrentWindow } from '@tauri-apps/api/window';
import { pickTheme, type Theme } from './theme';

const KEY = 'theme';
const system = matchMedia('(prefers-color-scheme: dark)');

export const theme = $state({ current: pickTheme(localStorage.getItem(KEY), system.matches) });

function apply() {
  document.documentElement.dataset.theme = theme.current;
}

/** Keeps the title bar in step with the page. */
function applyToWindow(chosen: Theme) {
  getCurrentWindow()
    .setTheme(chosen === 'night' ? 'dark' : 'light')
    .catch((error) => console.warn('Could not set the window theme', error));
}

export function startTheme() {
  apply();
  if (localStorage.getItem(KEY)) applyToWindow(theme.current);
  system.addEventListener('change', () => {
    theme.current = pickTheme(localStorage.getItem(KEY), system.matches);
    apply();
  });
}

export function toggleTheme() {
  theme.current = theme.current === 'night' ? 'day' : 'night';
  localStorage.setItem(KEY, theme.current);
  apply();
  applyToWindow(theme.current);
}
