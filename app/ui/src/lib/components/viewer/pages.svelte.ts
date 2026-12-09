// Fixed-size pages of rows fetched on demand, so a body of any size costs only what is on screen.

import { SvelteMap } from 'svelte/reactivity';
import { errorInfo } from '../../ipc';
import { notify } from '../../stores/notify';

export type PageLoader<T> = (
  start: number,
  count: number,
) => Promise<{ items: T[]; total: number }>;

export class Pages<T> {
  /** Row count; `null` until the first page tells it. */
  total = $state<number | null>(null);
  readonly #size: number;
  readonly #load: PageLoader<T>;
  readonly #pages = new SvelteMap<number, T[]>();
  /** Pages requested once; a failed page is reported and not retried in a loop. */
  readonly #requested = new Set<number>();
  /** Set once the source is gone: nothing more is loaded, late pages and errors are dropped. */
  #closed = false;

  constructor(size: number, load: PageLoader<T>, total: number | null = null) {
    this.#size = size;
    this.#load = load;
    this.total = total;
  }

  /** Row `i`, or `undefined` while its page is loading. */
  get(i: number): T | undefined {
    return this.#pages.get(Math.floor(i / this.#size))?.[i % this.#size];
  }

  /** Loads the pages covering rows `start..end` (at least the first page). */
  ensure(start: number, end: number) {
    if (this.#closed) return;
    const last = Math.floor(Math.max(start, end - 1) / this.#size);
    for (let page = Math.floor(start / this.#size); page <= last; page++) {
      if (this.#requested.has(page)) continue;
      this.#requested.add(page);
      this.#load(page * this.#size, this.#size).then(
        ({ items, total }) => {
          if (this.#closed) return;
          this.total = total;
          this.#pages.set(page, items);
        },
        (e) => {
          if (!this.#closed) notify.error(errorInfo(e));
        },
      );
    }
  }

  /** Stops loading: the source (a filter or diff document) was closed or replaced. */
  close() {
    this.#closed = true;
  }
}
