// The docs screen of the Users API collection: the navigation column with Overview, the requests and
// the saved examples of Create user, the Edit / Preview switch and Export over the Markdown docs.
import type { DocsEntry_Serialize, ExampleSummary_Serialize, TreeNode_Serialize } from '../../lib/bindings';
import App from '../../App.svelte';
import { docsTarget, view } from '../../lib/stores/view';
import { foldAuth } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

const OVERVIEW = [
  'Create, read, update and delete users of the CV platform. Every call needs a bearer token from **Auth › Login**. Rate limit: 600 requests per minute per token.',
  '',
  '## Endpoints',
  '',
  '| Method | Path | Summary |',
  '|---|---|---|',
  '| GET | `/users` | List users, paginated |',
  '| POST | `/users` | Create a user |',
  '| PUT | `/users/:id` | Replace a user |',
  '| DEL | `/users/:id` | Delete a user |',
].join('\n');

const DESCRIPTIONS: Record<string, string> = {
  'List users': 'Pages of 50 users, newest first. Filter with `?role=editor`.',
  'Create user': 'Creates a user and returns it with its new `id`. The email must be unique.',
};

/** Requests the mockup leaves out of the collection's docs. */
const UNDOCUMENTED = new Set(['Rename user']);

function example(id: string, requestId: string, name: string, status: number): ExampleSummary_Serialize {
  return { id, request_id: requestId, name, status, body: { len: 48, mime: 'application/json', is_text: true, wire_len: null } };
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
      url: node.url,
      examples:
        node.id === create
          ? [
              example('01J0FIXTUREE00000000000EX1', create, 'Created', 201),
              example('01J0FIXTUREE00000000000EX2', create, 'Email taken', 409),
              example('01J0FIXTUREE00000000000EX3', create, 'Invalid body', 422),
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
