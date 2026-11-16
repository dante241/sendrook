import { derived } from 'svelte/store';
import type { LayoutPrefs_Serialize } from '../bindings';
import { settings } from './settings';

export const MIN_RATIO = 0.15;
export const MAX_RATIO = 0.85;

const DEFAULT: LayoutPrefs_Serialize = {
  orientation: 'Vertical',
  sidebar_visible: true,
  sidebar_px: 260,
  split_ratio: 0.5,
  request_split_ratio: null,
};

/** Share of the primary request pane when two requests are shown side by side. */
const DEFAULT_REQUEST_SPLIT = 0.5;

export function clampRatio(r: number): number {
  return Math.min(MAX_RATIO, Math.max(MIN_RATIO, r));
}

function change(patch: Partial<LayoutPrefs_Serialize>) {
  return settings.update((s) => ({ ...s, layout: { ...s.layout, ...patch } }));
}

/** Panel layout from the user settings; every change is saved through `settings_set`. */
export const layout = {
  subscribe: derived(settings, (s) => s?.layout ?? DEFAULT).subscribe,
  toggleOrientation() {
    return settings.update((s) => ({
      ...s,
      layout: { ...s.layout, orientation: s.layout.orientation === 'Vertical' ? 'Horizontal' : 'Vertical' },
    }));
  },
  toggleSidebar() {
    return settings.update((s) => ({ ...s, layout: { ...s.layout, sidebar_visible: !s.layout.sidebar_visible } }));
  },
  /** Request pane share (clamped to 0.15–0.85) and/or sidebar width. */
  setSizes(sizes: { split_ratio?: number; sidebar_px?: number }) {
    const patch: Partial<LayoutPrefs_Serialize> = {};
    if (sizes.split_ratio !== undefined) patch.split_ratio = clampRatio(sizes.split_ratio);
    if (sizes.sidebar_px !== undefined) patch.sidebar_px = Math.round(sizes.sidebar_px);
    return change(patch);
  },
  /** Share of the primary pane of the two request panes (clamped to 0.15–0.85). */
  requestSplitRatio: derived(settings, (s) => clampRatio(s?.layout.request_split_ratio ?? DEFAULT_REQUEST_SPLIT)),
  /** Saves the share of the primary request pane; called once when a drag or key press ends. */
  setRequestSplit(ratio: number) {
    return change({ request_split_ratio: clampRatio(ratio) });
  },
};
