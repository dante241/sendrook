import { writable } from 'svelte/store';
import type { Id } from '../bindings';

/** The Assistant panel is open; closed means it is not mounted at all. */
export const assistantOpen = writable(false);

/**
 * Opens or closes the panel. The shell registers this as the `toggle-assistant` command handler where
 * the panel mounts; until then the command stays disabled.
 */
export function toggleAssistant(): void {
  assistantOpen.update((open) => !open);
}

/**
 * The request whose failed response the panel is asked to explain; the panel takes it (and clears it)
 * when it puts the question in the composer.
 */
export const explainTarget = writable<Id | null>(null);

/** Opens the panel asking it to explain the error of request `requestId`. */
export function explain(requestId: Id): void {
  explainTarget.set(requestId);
  assistantOpen.set(true);
}
