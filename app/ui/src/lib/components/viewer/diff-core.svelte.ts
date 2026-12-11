// One line diff computed by the engine and read in pages, shared by the viewer's compare and the
// History compare. The added/removed counts (and, when asked, the side-by-side pairing of rows) are
// read in the background, page by page, and published once complete; rows render as soon as their
// page arrives. Only the latest run counts: an older run's outcome and counting are dropped.

import type { DiffPart, DiffRow_Serialize, ResponseRef } from '../../bindings';
import { tCode } from '../../i18n';
import { errorInfo, ipc } from '../../ipc';
import { notify } from '../../stores/notify';
import { Pages } from './pages.svelte';
import { createTransformRunner } from './response-tools';

const PAGE_ROWS = 200;
/** Largest page `response_diff_page` returns. */
const COUNT_ROWS = 1000;

/** A side-by-side row: the diff row shown on the old (left) and new (right) side; `null` = blank. */
export type Pair = readonly [left: number | null, right: number | null];

export interface DiffDocument {
  document: string;
  total: number;
  pages: Pages<DiffRow_Serialize>;
}

export class DiffCore {
  running = $state(false);
  /** Translated engine error of the latest run. */
  error = $state<string | null>(null);
  diff = $state<DiffDocument | null>(null);
  counts = $state<{ added: number; removed: number } | null>(null);
  /** Header names added, removed or changed; set by a headers diff only. */
  changedHeaders = $state<number | null>(null);
  /** Rows paired for side by side, once read; only kept when the core was made with `pairs`. */
  pairs = $state.raw<Pair[] | null>(null);
  readonly empty = $derived(
    this.diff !== null && (this.diff.total === 0 || (this.counts !== null && this.counts.added + this.counts.removed === 0)),
  );

  readonly #runner = createTransformRunner();
  readonly #withPairs: boolean;
  #seq = 0;

  constructor(options: { pairs?: boolean } = {}) {
    this.#withPairs = options.pairs ?? false;
  }

  /**
   * Diffs `current` against `baseline`. Resolves `false` when the run was cancelled (the diff shown
   * before, if any, stays) and `true` otherwise, including when it failed (`error` is set).
   */
  async run(current: ResponseRef, baseline: ResponseRef, part: DiffPart = 'body'): Promise<boolean> {
    const n = ++this.#seq;
    this.error = null;
    this.running = true;
    try {
      const result = await this.#runner.run('diff', { current, baseline, part });
      if (n !== this.#seq) return true;
      if (!result) return false;
      this.#drop();
      const document = result.id;
      const pages = new Pages<DiffRow_Serialize>(
        PAGE_ROWS,
        async (start, rows) => {
          const page = await ipc.call('response_diff_page', { document, start, count: rows });
          return { items: page.rows, total: page.total_rows };
        },
        result.total_lines,
      );
      this.diff = { document, total: result.total_lines, pages };
      this.changedHeaders = result.changed_headers ?? null;
      void this.#count(n, document, result.total_lines);
      return true;
    } catch (e) {
      if (n !== this.#seq) return true;
      this.#drop();
      const info = errorInfo(e);
      this.error = tCode(info.code, info.detail);
      return true;
    } finally {
      if (n === this.#seq) this.running = false;
    }
  }

  /** Cancels the running diff; its `run` resolves `false`. */
  cancel(): Promise<void> {
    return this.#runner.cancel();
  }

  /** Drops the shown diff and frees it in the engine. */
  clear() {
    this.#seq++;
    this.running = false;
    this.error = null;
    this.#drop();
    void this.#runner.close();
  }

  #drop() {
    this.diff?.pages.close();
    this.diff = null;
    this.counts = null;
    this.changedHeaders = null;
    this.pairs = null;
  }

  /** Counts inserted and deleted rows of `document` (and pairs them), one page at a time, while run `n` is shown. */
  async #count(n: number, document: string, total: number) {
    let added = 0;
    let removed = 0;
    const pairs: Pair[] = [];
    /** Deleted rows not yet matched with an inserted one. */
    let waiting: number[] = [];
    const flush = () => {
      for (const d of waiting) pairs.push([d, null]);
      waiting = [];
    };
    try {
      for (let start = 0; start < total; start += COUNT_ROWS) {
        const page = await ipc.call('response_diff_page', { document, start, count: COUNT_ROWS });
        if (n !== this.#seq) return;
        page.rows.forEach((row, k) => {
          const i = page.start + k;
          if (row.kind === 'insert') {
            added++;
            if (this.#withPairs) pairs.push([waiting.shift() ?? null, i]);
          } else if (row.kind === 'delete') {
            removed++;
            if (this.#withPairs) waiting.push(i);
          } else if (this.#withPairs) {
            flush();
            pairs.push([i, i]);
          }
        });
      }
    } catch (e) {
      if (n === this.#seq) notify.error(errorInfo(e));
      return;
    }
    if (n !== this.#seq) return;
    flush();
    this.counts = { added, removed };
    if (this.#withPairs) this.pairs = pairs;
  }

  destroy() {
    this.#seq++;
    this.diff?.pages.close();
    void this.#runner.close();
  }
}
