// What the environments view shows, shared by its parts in the sidebar (the scopes), the toolbar
// (Table/YAML, Duplicate, Use) and the content area (the variables and their cards).
import { writable } from 'svelte/store';
import type { EnvironmentSnapshot } from '../../bindings';
import { t, tCode } from '../../i18n';
import { env } from '../../stores/env';
import { notify } from '../../stores/notify';

/** The scope on display: the globals, one environment, or a read-only source. */
export type EnvScope = { kind: 'globals' } | { kind: 'env'; id: string } | { kind: 'source'; source: 'dotenv' | 'os' };

export const envScope = writable<EnvScope>({ kind: 'globals' });
/** The chosen environment shown as its table or as the text of its file. */
export const envMode = writable<'table' | 'yaml'>('table');
/** Text of the sidebar's filter field while the view is open. */
export const envFilter = writable('');

/** Toolbar title and subtitle of the view for `scope`. */
export function envHeading(scope: EnvScope, snap: EnvironmentSnapshot | null): { title: string; subtitle: string } {
  if (scope.kind === 'source') return { title: t(scope.source === 'dotenv' ? 'env-source-dotenv' : 'env-source-os'), subtitle: '' };
  const e = scope.kind === 'env' ? snap?.environments.find((x) => x.id === scope.id) : undefined;
  const rows = e ? (e.variables ?? []) : (snap?.globals ?? []);
  const count = rows.filter((v) => v.enabled ?? true).length;
  return { title: e?.name ?? t('env-globals'), subtitle: t('env-subtitle', { count }) };
}

/** Deletes environment `target` without asking; the status message offers Undo (and says when the
 *  engine could not use the Trash). A deleted environment that was on display falls back to the globals. */
export async function removeEnvironment(target: { id: string; name: string }): Promise<void> {
  const receipt = await env.remove(target.id);
  if (!receipt) return;
  envScope.update((s) => (s.kind === 'env' && s.id === target.id ? { kind: 'globals' } : s));
  const deleted = { name: target.name };
  const opts = {
    undo: async () => {
      await env.restore(receipt.undo);
      envScope.set({ kind: 'env', id: target.id });
    },
    warnings: receipt.warnings,
  };
  const [first] = receipt.warnings;
  if (first) {
    const warning = tCode(first.code, first.args ?? undefined);
    notify.status('env-deleted-warned', { deleted: t('notify-env-deleted', deleted), warning }, opts);
  } else notify.status('notify-env-deleted', deleted, opts);
}
