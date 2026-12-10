// Moving this window to another workspace (recent item, Open Folder…, a new workspace): asks first
// while requests have unsaved drafts. Also the small display helpers the switcher and Welcome share.
import { open } from '@tauri-apps/plugin-dialog';
import { get, writable } from 'svelte/store';
import { t } from '../../i18n';
import { errorInfo, ipc } from '../../ipc';
import { notify } from '../../stores/notify';
import { workspace } from '../../stores/workspace';

/** A switch waiting for the answer about unsaved drafts (`SwitchConfirm` shows it). */
export interface PendingSwitch {
  run: () => Promise<boolean>;
  dirty: string[];
}

export const pendingSwitch = writable<PendingSwitch | null>(null);

/** Requests with unsaved drafts; none when no workspace is open yet. */
async function unsaved(): Promise<string[]> {
  try {
    return await ipc.call('workspace_dirty');
  } catch {
    return [];
  }
}

/** Runs `run` right away, or asks first while drafts are unsaved. */
export async function switchWorkspace(run: () => Promise<boolean>): Promise<void> {
  const dirty = await unsaved();
  if (dirty.length > 0) pendingSwitch.set({ run, dirty });
  else await run();
}

/** The answer to the pending switch: save the drafts first, switch losing them, or stay. */
export async function answerSwitch(answer: 'save' | 'discard' | 'cancel'): Promise<void> {
  const pending = get(pendingSwitch);
  pendingSwitch.set(null);
  if (!pending || answer === 'cancel') return;
  if (answer === 'save') for (const id of pending.dirty) if (!(await workspace.saveRequest(id))) return;
  await pending.run();
}

/** The folder the user picks in the native folder picker; null when cancelled. */
export async function pickFolder(titleKey: string): Promise<string | null> {
  try {
    const path = await open({ directory: true, title: t(titleKey) });
    return typeof path === 'string' ? path : null;
  } catch (e) {
    notify.error(errorInfo(e));
    return null;
  }
}

/** Open Folder…: picks a folder and opens it in this window. */
export async function openFolder(): Promise<void> {
  const path = await pickFolder('workspace-pick-open');
  if (path) await switchWorkspace(() => workspace.open(path));
}

export function basename(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;
}

/** `path` with the user's home folder written as `~`. */
export function shortPath(path: string): string {
  return path.replace(/^(\/Users\/[^/]+|\/home\/[^/]+|[A-Za-z]:\\Users\\[^\\]+)(?=$|[\\/])/, '~');
}

/** The two letters naming a workspace: the first two letters or digits of its name. */
export function initials(name: string): string {
  return [...name.replace(/[^\p{L}\p{N}]+/gu, '')].slice(0, 2).join('').toUpperCase();
}

const AVATARS = ['blue', 'indigo', 'purple', 'pink', 'red', 'orange', 'green', 'teal'] as const;

/** The avatar colour of a workspace (`.ws-ico.tint-<colour>` in components.css): the same for the same name. */
export function avatarColor(name: string): (typeof AVATARS)[number] {
  let hash = 0;
  for (const ch of name) hash = (hash * 31 + ch.codePointAt(0)!) >>> 0;
  return AVATARS[hash % AVATARS.length];
}
