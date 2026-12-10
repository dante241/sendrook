import { writable } from 'svelte/store';

const shown = writable(true);

/** Whether this window shows its response pane (the inspector); the workspace saves it per window in `local.yaml`. */
export const inspector = {
  subscribe: shown.subscribe,
  set: shown.set,
  toggle() {
    shown.update((v) => !v);
  },
};
