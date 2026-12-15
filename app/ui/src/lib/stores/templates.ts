import { derived, get, writable, type Readable } from 'svelte/store';
import type { ErrorInfo, KeyValue_Deserialize, TemplateInfo_Serialize, TemplateList_Serialize } from '../bindings';
import { errorInfo, ipc, listenWindow } from '../ipc';
import { notify } from './notify';

// The open workspace's request templates and snippets (`template_list`) in the main window: read when
// the workspace opens or changes and again on `templates://changed`. Saving a template asks for its name
// in the window's prompt (`askTemplateName`), and a body snippet is chosen in the palette
// (`pickBodySnippet`); both are answered by the App.

export const TEMPLATES_CHANGED = 'templates://changed';

const list = writable<TemplateList_Serialize | null>(null);
/** Bumped by `resetTemplates`: a list answered for an older generation belongs to another workspace. */
let generation = 0;

/** Request templates, by name. */
export const requestTemplates: Readable<TemplateInfo_Serialize[]> = derived(list, (l) => (l?.items ?? []).filter((t) => t.kind === 'request'));
/** Snippets, by name. */
export const snippets: Readable<TemplateInfo_Serialize[]> = derived(list, (l) => (l?.items ?? []).filter((t) => t.kind === 'snippet'));

/** Reads the templates of the open workspace; a failure becomes an error card. */
export async function loadTemplates(): Promise<void> {
  const gen = generation;
  try {
    const next = await ipc.call('template_list');
    if (gen === generation) list.set(next);
  } catch (e) {
    if (gen === generation) notify.error(errorInfo(e));
  }
}

/** Forgets the list (another workspace opens); answers still on their way are dropped. */
export function resetTemplates(): void {
  generation++;
  list.set(null);
}

/** Reads the list again whenever a template file of this window's workspace changes. */
export function followTemplates(): Promise<() => void> {
  return listenWindow(TEMPLATES_CHANGED, () => void loadTemplates());
}

/** What a name is asked for: the draft of a request, or the headers and body of a new snippet. */
export type TemplateAsk =
  | { kind: 'request'; requestId: string; name: string }
  | { kind: 'snippet'; headers: KeyValue_Deserialize[]; body: string | null };

const asking = writable<TemplateAsk | null>(null);
/** The save waiting for its name, if any. */
export const templateAsk: Readable<TemplateAsk | null> = { subscribe: asking.subscribe };

export function askTemplateName(ask: TemplateAsk | null): void {
  asking.set(ask);
}

/**
 * Saves what `ask` names as template `name`, then reports it (the first warning, such as a dropped
 * credential, in the words of its code). Resolves with the error when the engine refused, so a name
 * already taken can be offered for replacing.
 */
export async function saveTemplate(ask: TemplateAsk, name: string, replace: boolean): Promise<ErrorInfo | null> {
  try {
    const saved =
      ask.kind === 'request'
        ? await ipc.call('template_save_request', { requestId: ask.requestId, name, replace })
        : await ipc.call('template_save_snippet', { name, snippet: { name, headers: ask.headers, body: ask.body }, replace });
    const [first] = saved.warnings;
    if (first) notify.status(first.code.replaceAll('.', '-'), first.args ?? {}, { warnings: saved.warnings });
    else notify.status(ask.kind === 'request' ? 'sidebar-save-template-saved' : 'editor-snippet-saved', { name: saved.info.name });
    return null;
  } catch (e) {
    return errorInfo(e);
  }
}

const picking = writable<((path: string | null) => void) | null>(null);
/** Set while the palette lists the body snippets to choose from; call it with the chosen path, `null` to dismiss. */
export const snippetPick: Readable<((path: string | null) => void) | null> = { subscribe: picking.subscribe };

/** Lets the user choose a body snippet in the palette; its path, `null` when dismissed. */
export function pickBodySnippet(): Promise<string | null> {
  get(picking)?.(null);
  return new Promise((resolve) =>
    picking.set((path) => {
      picking.set(null);
      resolve(path);
    }),
  );
}

/** Opens the Extensions window on `item` (`templates`, …), or as it was with `null`. */
export async function openExtensions(item: string | null): Promise<void> {
  try {
    await ipc.call('window_open_extensions', { item });
  } catch (e) {
    notify.error(errorInfo(e));
  }
}
