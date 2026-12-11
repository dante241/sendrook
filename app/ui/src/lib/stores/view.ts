import { writable } from 'svelte/store';
import type { Id } from '../bindings';

/** What the content area of the main window shows. */
export type View = 'requests' | 'environments' | 'docs' | 'history';

export const view = writable<View>('requests');

/** Collection the docs view shows. */
export const docsTarget = writable<Id | null>(null);

/** Rows picked in the sidebar tree; more than one after ⌘-click or Shift-click. */
export const treeSelection = writable<Id[]>([]);
