import { writable } from 'svelte/store';
import type { Id } from '../bindings';

/** What the content area of the main window shows. */
export type View = 'requests' | 'environments' | 'docs';

export const view = writable<View>('requests');

/** Collection the docs view shows. */
export const docsTarget = writable<Id | null>(null);
