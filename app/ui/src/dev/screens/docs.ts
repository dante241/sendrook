// The docs screen of the Users API collection: its navigation as the window sidebar (Overview, the
// requests and the saved examples of Create user), the Edit / Preview switch and Export in the window
// toolbar, and the Overview with the description, the endpoints and the examples of Create user.
import type { DocsEntry_Serialize, DocsExample_Serialize, TreeNode_Serialize } from '../../lib/bindings';
import App from '../../App.svelte';
import { docsTarget, view } from '../../lib/stores/view';
import { foldAuth } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

const OVERVIEW =
  'Create, read, update and delete users of the CV platform. Every call needs a bearer token from [Auth › Login](https://docs.cv.vn/auth). Rate limit: [LIMIT] requests per minute per token.';

const DESCRIPTIONS: Record<string, string> = {
  'List users': 'List users, paginated.\n\nPages of 50 users, newest first. Filter with `?role=editor`.',
  'Create user': 'Create a user.\n\nReturns it with its new `id`. The email must be unique.',
  'Update user': 'Replace a user.',
  'Delete user': 'Delete a user.',
};

/** The mockup's paths for the requests that take a user id. */
const URLS: Record<string, string> = {
  'Update user': '{{baseUrl}}/users/:id',
  'Delete user': '{{baseUrl}}/users/:id',
};

/** Requests the mockup leaves out of the collection's docs. */
const UNDOCUMENTED = new Set(['Rename user']);

/** Dec 6 of the fixture year, midday. */
const SAVED = Date.UTC(2026, 11, 6, 12);

function example(id: string, requestId: string, name: string, status: number, reason: string, preview: string, file: string): DocsExample_Serialize {
  return { id, request_id: requestId, name, status, reason, preview, file: `Users API/${file}`, saved_unix_ms: SAVED };
}

/** The collection's docs entries in tree order. */
function entries(collection: TreeNode_Serialize, create: string): DocsEntry_Serialize[] {
  const out: DocsEntry_Serialize[] = [];
  const walk = (node: TreeNode_Serialize, parent: string | null) => {
    if (UNDOCUMENTED.has(node.name)) return;
    out.push({
      id: node.id,
      parent,
      kind: node.kind,
      name: node.name,
      description: parent === null ? OVERVIEW : (DESCRIPTIONS[node.name] ?? ''),
      method: node.method,
      url: URLS[node.name] ?? node.url,
      examples:
        node.id === create
          ? [
              example('01J0FIXTUREE00000000000EX1', create, 'Created', 201, 'Created', '{ "id": 43, "email": "an@cv.vn" }', 'create-user.201-created.example.yaml'),
              example('01J0FIXTUREE00000000000EX2', create, 'Email taken', 409, 'Conflict', '{ "error": "email_taken" }', 'create-user.409-email-taken.example.yaml'),
              example('01J0FIXTUREE00000000000EX3', create, 'Invalid body', 422, 'Unprocessable Entity', '{ "error": "invalid_body" }', 'create-user.422-invalid-body.example.yaml'),
            ]
          : [],
    });
    for (const child of node.children) walk(child, node.id);
  };
  walk(collection, null);
  return out;
}

export default {
  root: 'docs-view',
  async setup(ctx) {
    const id = ctx.data.ids.users;
    const collection = ctx.data.tree.nodes.find((n) => n.id === id)!;
    const all = entries(collection, ctx.data.ids.create);
    ctx.mockIpc({ collection_docs: () => ({ collection_id: id, entries: all, next: null }) });
    ctx.mount(App, {});
    await foldAuth(ctx);
    // The restored active tab brings the requests back: open the docs once it is on screen.
    const tab = `[data-testid="tab"][data-request-id="${ctx.data.activeTab}"]`;
    for (let i = 0; i < 60 && !document.querySelector(tab); i++) await new Promise((r) => setTimeout(r, 50));
    docsTarget.set(id);
    view.set('docs');
  },
} satisfies FixtureScreenModule;
