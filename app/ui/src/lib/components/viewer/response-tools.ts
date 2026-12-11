// Filter and diff jobs of one viewer tool. Each run gets a fresh job id; the engine keeps the result
// as a document read in pages. Only the latest run's result is kept: an older result arriving late is
// closed at once, and a shown result is closed when a newer one replaces it or the tool closes.

import type { DiffPart, FilterLanguage, FilterSpec, ResponseRef, TransformView } from '../../bindings';
import { errorInfo, ipc } from '../../ipc';
import { notify } from '../../stores/notify';

const CROCKFORD = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';

/** A ULID: 48-bit millisecond time then 80 random bits, in Crockford base32. */
export function newUlid(): string {
  let out = '';
  let time = Date.now();
  for (let i = 0; i < 10; i++) {
    out = CROCKFORD[time % 32] + out;
    time = Math.floor(time / 32);
  }
  for (const b of crypto.getRandomValues(new Uint8Array(16)))
    out += CROCKFORD[b & 31];
  return out;
}

export interface FilterArgs {
  source: ResponseRef;
  spec: FilterSpec;
}

export interface DiffArgs {
  current: ResponseRef;
  baseline: ResponseRef;
  part: DiffPart;
}

export interface TransformRunner {
  /**
   * Runs a filter or diff. Resolves with the new document, or `null` when the job was cancelled or a
   * later run (or `close`) superseded it. Rejects with the engine error of the latest run.
   */
  run(kind: 'filter', args: FilterArgs): Promise<TransformView | null>;
  run(kind: 'diff', args: DiffArgs): Promise<TransformView | null>;
  /** Cancels the running job, if any; its `run` resolves with `null`. */
  cancel(): Promise<void>;
  /** Cancels the running job and closes the shown document. */
  close(): Promise<void>;
}

async function closeDocument(document: string) {
  try {
    await ipc.call('response_document_close', { document });
  } catch (e) {
    notify.error(errorInfo(e));
  }
}

export function createTransformRunner(): TransformRunner {
  /** Number of the latest run; a run whose number is no longer this is stale. */
  let latest = 0;
  let running: string | null = null;
  let shown: string | null = null;

  async function cancel() {
    const job = running;
    if (job === null) return;
    try {
      await ipc.call('response_transform_cancel', { job });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  async function run(
    kind: 'filter' | 'diff',
    args: FilterArgs | DiffArgs,
  ): Promise<TransformView | null> {
    const n = ++latest;
    const job = newUlid();
    running = job;
    let view: TransformView | null;
    try {
      view =
        kind === 'filter'
          ? await ipc.call('response_filter', { job, ...(args as FilterArgs) })
          : await ipc.call('response_diff', { job, ...(args as DiffArgs) });
    } catch (e) {
      if (n !== latest) return null;
      running = null;
      throw e;
    }
    if (n !== latest) {
      if (view) void closeDocument(view.id);
      return null;
    }
    running = null;
    if (view) {
      if (shown !== null) void closeDocument(shown);
      shown = view.id;
    }
    return view;
  }

  return {
    run: run as TransformRunner['run'],
    cancel,
    async close() {
      latest++;
      const doc = shown;
      shown = null;
      await cancel();
      running = null;
      if (doc !== null) await closeDocument(doc);
    },
  };
}

/** The language of filter `expression`: JSONPath starts at the root `$` (`$`, `$.a`, `$[0]`), anything else is jq. */
export function filterLanguage(expression: string): FilterLanguage {
  return /^\s*\$(?:$|[.[\s])/.test(expression) ? 'json_path' : 'jq';
}
