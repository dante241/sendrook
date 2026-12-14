// The API Design window as in the mockup: `users.openapi.yaml` (1 error, 2 warnings) open above
// `petstore.yaml`, the artboard's 17-line text in the editor and its three problems in the Problems
// panel, the error row selected. The docs and sync screens reuse the window with their own specs.
import ApiDesignWindow from '../../ApiDesignWindow.svelte';
import type { SpecEntry_Serialize, SpecLint_Serialize } from '../../lib/bindings';
import { current, lint, selectedProblem, specs, view } from '../../lib/stores/apidesign';
import { shown } from '../main-window';
import type { FixtureContext, FixtureScreenModule } from '../fixture';
import type { FixtureHandlers } from '../fixture-data';

export const USERS = 'specs/users.openapi.yaml';

/** The artboard text of `users.openapi.yaml` (17 lines, LF; no newline after the last, so the editor shows 17 lines). */
const USERS_TEXT = `openapi: 3.1.0
info:
  title: Users API
  version: 1.4.0
paths:
  /users:
    get:
      summary: list users
      responses:
        '200':
          $ref: '#/components/responses/UserList'
  /users/{id}:
    delete:
      responses: {}
components:
  responses:
    UserList:`;

/** The lint of the artboard text; `paths: 4` as the artboard's subtitle has it. */
const USERS_LINT: SpecLint_Serialize = {
  version: '3.1.0',
  paths: 4,
  operations: 5,
  errors: 1,
  warnings: 2,
  hints: 0,
  problems: [
    {
      rule: 'summary-capital',
      code: 'spec.summary_lowercase',
      severity: 'warning',
      path: ['paths', '/users', 'get', 'summary'],
      line: 8,
      column: 7,
      end_line: 8,
      end_column: 14,
      args: { operation: 'GET /users' },
      message: 'Summary should start with a capital letter',
    },
    {
      rule: 'operation-responses',
      code: 'spec.operation_no_responses',
      severity: 'error',
      path: ['paths', '/users/{id}', 'delete'],
      line: 14,
      column: 7,
      end_line: 14,
      end_column: 16,
      args: { operation: 'DELETE /users/{id}' },
      message: 'Operation must define at least one response',
    },
    {
      rule: 'response-description',
      code: 'spec.response_no_description',
      severity: 'warning',
      path: ['components', 'responses', 'UserList'],
      line: 17,
      column: 5,
      end_line: 17,
      end_column: 13,
      args: {},
      message: 'Response is missing a description',
    },
  ],
};

/** A spec of the window: its sidebar entry, its text on disk and the lint of that text. */
export interface SpecFile {
  entry: SpecEntry_Serialize;
  text: string;
  lint: SpecLint_Serialize;
}

const entry = (path: string, version: string, revision: string, errors = 0, warnings = 0): SpecEntry_Serialize => ({
  path,
  name: path.split('/').at(-1)!,
  version,
  errors,
  warnings,
  revision,
  collections: [],
});

export const USERS_FILE: SpecFile = { entry: entry(USERS, '3.1.0', 'r1', 1, 2), text: USERS_TEXT, lint: USERS_LINT };

/** A spec without problems. */
export const clean = (version: string, paths: number, operations: number): SpecLint_Serialize => ({
  version,
  paths,
  operations,
  errors: 0,
  warnings: 0,
  hints: 0,
  problems: [],
});

const PETSTORE: SpecFile = {
  entry: entry('specs/petstore.yaml', '3.0.3', 'r2'),
  text: 'openapi: 3.0.3\ninfo:\n  title: Petstore\n  version: 1.0.0\npaths: {}\n',
  lint: clean('3.0.3', 0, 0),
};

/**
 * Mounts the window on `files` (listed in this order; the first one opens, as in the app), `extra` on
 * top, and waits for the open spec's lint in the Problems panel or its empty state.
 */
export async function apiDesignWindow(ctx: FixtureContext, files: SpecFile[], extra: FixtureHandlers = {}): Promise<void> {
  // The window's stores outlive an earlier screen's install: start from a fresh window.
  specs.set([]);
  current.set(null);
  lint.set(null);
  selectedProblem.set(null);
  view.set('editor');
  const byPath = new Map(files.map((f) => [f.entry.path, f]));
  ctx.mockIpc({
    spec_list: () => files.map((f) => f.entry),
    spec_read: ({ path }: { path: string }) => ({ path, text: byPath.get(path)!.text, revision: byPath.get(path)!.entry.revision }),
    spec_lint: ({ text }: { text: string }) => files.find((f) => f.text === text)?.lint ?? clean('3.1.0', 0, 0),
    spec_save: ({ path }: { path: string }) => byPath.get(path)!.entry.revision,
    ...extra,
  });
  ctx.mount(ApiDesignWindow, {});
  await shown('[data-testid="spec-problem"], [data-testid="spec-problems-none"]');
}

export default {
  root: 'spec-problems',
  setup: (ctx) => apiDesignWindow(ctx, [USERS_FILE, PETSTORE]),
} satisfies FixtureScreenModule;
