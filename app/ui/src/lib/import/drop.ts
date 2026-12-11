// Files dragged from the OS onto the window, as the WebView reports them. HTML5 drags inside the page
// (sidebar rows, table rows, tabs) never reach here. Tests and the fixture mode swap the source with
// `setDropBackend`.

import { getCurrentWebview } from '@tauri-apps/api/webview';

export type DropEvent =
  | { type: 'enter'; paths: string[] }
  | { type: 'over' }
  | { type: 'leave' }
  | { type: 'drop'; paths: string[] };

export type DropBackend = (handler: (e: DropEvent) => void) => Promise<() => void>;

const tauriBackend: DropBackend = (handler) =>
  getCurrentWebview().onDragDropEvent(({ payload }) => {
    switch (payload.type) {
      case 'enter':
      case 'drop':
        handler({ type: payload.type, paths: payload.paths });
        break;
      case 'over':
        handler({ type: 'over' });
        break;
      case 'leave':
        handler({ type: 'leave' });
        break;
    }
  });

let backend: DropBackend | null = null;

export function setDropBackend(next: DropBackend | null): void {
  backend = next;
}

/** Calls `handler` for each drag of files over the window; resolves to the function that stops listening. */
export function listenDrop(handler: (e: DropEvent) => void): Promise<() => void> {
  return (backend ?? tauriBackend)(handler);
}
