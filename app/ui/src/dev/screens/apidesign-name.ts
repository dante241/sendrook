// The New Spec sheet of the API Design window after the engine refused a long name: a spec of that
// name already exists, so the error reads under the field and the sheet stays open.
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';
import { apiDesignWindow, clean, USERS_FILE, type SpecFile } from './apidesign';

const LONG = 'quan-ly-don-hang-va-thanh-toan-cua-cua-hang-demo.openapi.yaml';

/** A spec whose file name runs longer than the sheets are wide. */
export const LONG_FILE: SpecFile = {
  entry: {
    path: `specs/${LONG}`,
    name: LONG,
    version: '3.1.0',
    errors: 0,
    warnings: 0,
    revision: 'r3',
    collections: [],
  },
  text: 'openapi: 3.1.0\ninfo:\n  title: Orders\n  version: 1.0.0\npaths: {}\n',
  lint: clean('3.1.0', 0, 0),
};

export default {
  root: 'spec-name-sheet',
  async setup(ctx) {
    await apiDesignWindow(ctx, [USERS_FILE, LONG_FILE], {
      spec_create: () => {
        throw { code: 'spec.exists', message: 'exists', detail: { path: LONG_FILE.entry.path } };
      },
    });
    (await shown('[data-testid="spec-new"]'))?.click();
    const input = await shown<HTMLInputElement>('[data-testid="spec-name-input"]');
    if (input) {
      input.value = LONG;
      input.dispatchEvent(new Event('input', { bubbles: true }));
    }
    (await shown('[data-testid="spec-name-ok"]:not(:disabled)'))?.click();
    await shown('[data-testid="spec-name-input"][aria-invalid="true"]');
  },
} satisfies FixtureScreenModule;
