// Markdown rendering (sanitised, links only http/https/#), description editing
// and the collection docs screen.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { executeCommand } from '../../../src/lib/commands';
import { renderMarkdown } from '../../../src/lib/markdown';
import {
  ID,
  bootWorkspace,
  byTestId,
  callCount,
  contextMenu,
  defaultRequests,
  errorInfo,
  exampleSummary,
  lastCall,
  one,
  openRequest,
  press,
  request,
  requestTab,
  row,
  tabs,
  tabRequestId,
  toast,
  typeInto,
  type Json,
} from '../harness';
import { find, findWhere, settle, trCode } from './helpers';

function html(markup: string): HTMLElement {
  const t = document.createElement('template');
  t.innerHTML = markup;
  const div = document.createElement('div');
  div.appendChild(t.content);
  return div;
}

describe('rendering Markdown', () => {
  it('renders headings, lists, tables, code, quotes, emphasis and safe links', async () => {
    const md = [
      '# A',
      '',
      '- x',
      '',
      '| a | b |',
      '|---|---|',
      '| 1 | 2 |',
      '',
      'Some `code` here.',
      '',
      '```',
      'block',
      '```',
      '',
      '> q',
      '',
      '**b** [x](https://a.b) [h](#h)',
    ].join('\n');
    const out = html(await renderMarkdown(md));
    for (const sel of ['h1', 'ul > li', 'table', 'code', 'pre', 'blockquote', 'strong']) {
      expect(out.querySelector(sel), sel).not.toBeNull();
    }
    const hrefs = Array.from(out.querySelectorAll('a')).map((a) => a.getAttribute('href'));
    expect(hrefs).toEqual(['https://a.b', '#h']);
  });

  it('strips active content and presentational or identifying attributes', async () => {
    const md = [
      '<script>alert(1)</script>',
      '<img src=x onerror=alert(1)>',
      '<iframe src="https://e"></iframe>',
      '<svg><circle/></svg>',
      '<math><mi>x</mi></math>',
      '<form><input></form>',
      '<style>p{}</style>',
      '<p style="color:red" id="i" name="n" class="c" onclick="x()">text</p>',
    ].join('\n\n');
    const out = html(await renderMarkdown(md));
    for (const tag of ['script', 'img', 'iframe', 'svg', 'math', 'form', 'style', 'input']) {
      expect(out.querySelector(tag), tag).toBeNull();
    }
    for (const el of Array.from(out.querySelectorAll('*'))) {
      for (const attr of Array.from(el.attributes)) {
        expect(['style', 'id', 'name', 'class'].includes(attr.name) || attr.name.startsWith('on'), `${el.tagName} ${attr.name}`).toBe(false);
      }
    }
  });

  it.each([
    'javascript:alert(1)',
    'JaVaScRiPt:x',
    '&#106;avascript:x',
    'data:text/html,x',
    'file:///etc/passwd',
    'tauri://x',
    'ipc://x',
    'vbscript:x',
  ])('a link to %s keeps its text but loses its href', async (href) => {
    const out = html(await renderMarkdown(`[click me](${href})`));
    const a = out.querySelector('a');
    if (a) expect(a.hasAttribute('href')).toBe(false);
    expect(out.textContent).toContain('click me');
  });

  it('raw HTML shows as text and images are not rendered', async () => {
    const out = html(await renderMarkdown('<b>x</b> and ![a](https://t/x.png)'));
    expect(out.querySelector('b')).toBeNull();
    expect(out.textContent).toContain('<b>x</b>');
    expect(out.querySelector('img')).toBeNull();
  });

  it('Markdown libraries load lazily from one module', () => {
    const sources = import.meta.glob('../../../src/**/*.{ts,svelte}', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
    const users = Object.entries(sources)
      .filter(([path]) => !/\.test\.ts$/.test(path))
      .filter(([, text]) => /from\s+['"](marked|dompurify)['"]|import\(\s*['"](marked|dompurify)['"]\s*\)/.test(text))
      .map(([path]) => path.replace(/^.*\/src\//, 'src/'));
    expect(users).toEqual(['src/lib/markdown.ts']);
    for (const [path, text] of Object.entries(sources)) {
      if (!/src\/(App\.svelte|main\.ts)$/.test(path)) continue;
      expect(/^\s*import\s[^;]*from\s+['"][^'"]*\/markdown(\.ts)?['"]/m.test(text), path).toBe(false);
    }
  });
});

const LINKED = request(ID.list, 'List users', 'GET', 'https://api.x/users', { description: '# Users\n\nSee [docs](https://a.b).' });

async function requestDocs(patch: Json = {}) {
  const requests = { ...defaultRequests(), [ID.list]: LINKED };
  const booted = await bootWorkspace({ requests, ...patch });
  await openRequest(ID.list, true);
  await requestTab('docs');
  const editor = await find('desc-editor');
  return { ...booted, editor };
}

describe('descriptions', () => {
  it('a request description has edit and preview modes, the preview rendered as Markdown', async () => {
    const { editor } = await requestDocs();
    expect(one('desc-edit', editor)).not.toBeNull();
    await fireEvent.click(one('desc-preview', editor)!);
    const view = await find('markdown-view', editor);
    await waitFor(() => expect(view.querySelector('h1')?.textContent).toBe('Users'));
  });

  it('clicking a link opens it through the backend exactly once', async () => {
    const { editor } = await requestDocs();
    await fireEvent.click(one('desc-preview', editor)!);
    const view = await find('markdown-view', editor);
    const link = await waitFor(() => {
      const a = view.querySelector('a');
      if (!a) throw new Error('no link rendered');
      return a;
    });
    const event = new MouseEvent('click', { bubbles: true, cancelable: true });
    link.dispatchEvent(event);
    await settle();
    expect(event.defaultPrevented).toBe(true);
    expect(callCount('app_open_link')).toBe(1);
    expect(lastCall('app_open_link')).toEqual({ url: 'https://a.b' });
  });

  it('editing a request description dirties the tab and Mod+S saves the request', async () => {
    const { editor } = await requestDocs();
    await fireEvent.click(one('desc-edit', editor)!);
    const input = await find('desc-input', editor);
    await typeInto(input, 'New text');
    await waitFor(() => expect(lastCall('request_edit')?.edit).toEqual({ Description: 'New text' }));
    await waitFor(() => {
      const tab = tabs().find((t) => tabRequestId(t) === ID.list);
      expect(tab?.hasAttribute('data-dirty')).toBe(true);
    });
    press('s', { mod: true, code: 'KeyS' }, input);
    await waitFor(() => expect(lastCall('request_save')).toEqual({ id: ID.list }));
  });
});

async function openCollectionDocs(patch: Json = {}) {
  const booted = await bootWorkspace(patch);
  await contextMenu(await row(ID.users), 'ctx-collection-docs');
  const docs = await find('collection-docs');
  return { ...booted, docs };
}

/** The collection docs switch Edit / Preview in the docs screen's toolbar (`docs-mode`). */
async function saveDescription(editor: HTMLElement, text: string) {
  await fireEvent.click(one('docs-mode-edit')!);
  const input = await find('desc-input', editor);
  await typeInto(input, text);
  press('s', { mod: true, code: 'KeyS' }, input);
  await settle();
  if (callCount('item_set_description') === 0) await fireEvent.click(one('docs-mode-preview')!);
  return input;
}

/** Picks entry `id` in the docs navigation (the window sidebar) and returns its section on the page that opens. */
async function openPage(id: string, docs: HTMLElement): Promise<HTMLElement> {
  await fireEvent.click(await findWhere('docs-nav-item', (e) => e.dataset.id === id));
  return findWhere('docs-entry', (e) => e.dataset.id === id, docs);
}

describe('collection docs', () => {
  it('a collection description is saved with item_set_description', async () => {
    const { docs } = await openCollectionDocs();
    const editor = await find('desc-editor', docs);
    await saveDescription(editor, 'Users API');
    await waitFor(() => expect(lastCall('item_set_description')).toEqual({ id: ID.users, value: 'Users API' }));
  });

  it('a failed description save keeps the typed text in edit mode and shows a translated toast', async () => {
    const { docs } = await openCollectionDocs({
      handlers: {
        item_set_description: () => {
          throw errorInfo('workspace.read_only');
        },
      },
    });
    const editor = await find('desc-editor', docs);
    await saveDescription(editor, 'Draft text');
    const t = await toast('workspace.read_only');
    expect(t.textContent).toContain(trCode('en', 'workspace.read_only'));
    const input = one('desc-input', editor) as HTMLTextAreaElement | null;
    expect(input).not.toBeNull();
    expect(input!.value).toBe('Draft text');
  });

  it('shows the collection description and its tree in order with method, URL, description and examples', async () => {
    const requests = defaultRequests();
    requests[ID.list] = { ...requests[ID.list], description: 'Lists every user' };
    const { docs } = await openCollectionDocs({
      requests,
      descriptions: { [ID.users]: 'All about users' },
      examples: { [ID.list]: [exampleSummary('01HXACCEPTE0000000000000E1', ID.list, 'Success', 200)] },
    });
    await waitFor(() => expect(docs.textContent).toContain('All about users'));
    const call = lastCall('collection_docs');
    expect(call.id).toBe(ID.users);
    // The tree in order is the docs navigation; each entry's page has its details.
    const items = await waitFor(() => {
      const e = byTestId('docs-nav-item');
      if (e.length < 6) throw new Error(`${e.length} entries`);
      return e;
    });
    const order = items.map((e) => e.dataset.id);
    expect(order.indexOf(ID.auth)).toBeLessThan(order.indexOf(ID.login));
    expect(order.indexOf(ID.login)).toBeLessThan(order.indexOf(ID.logout));
    expect(order.indexOf(ID.refresh)).toBeLessThan(order.indexOf(ID.list));
    expect(order.indexOf(ID.list)).toBeLessThan(order.indexOf(ID.del));
    const list = await openPage(ID.list, docs);
    expect(list.dataset.kind).toBe('request');
    expect(list.textContent).toContain('GET');
    expect(list.textContent).toContain('https://api.x/users');
    await waitFor(() => expect(list.textContent).toContain('Lists every user'));
    const ex = one('docs-example', list)!;
    expect(ex.textContent).toContain('Success');
    expect(ex.textContent).toContain('200');
  });

  it('the command opens the docs of the active request’s collection', async () => {
    await bootWorkspace();
    await openRequest(ID.list, true);
    await executeCommand('collection-docs');
    await find('collection-docs');
    expect(lastCall('collection_docs').id).toBe(ID.users);
  });

  it('pages of 500 entries are fetched on demand with the returned cursor', async () => {
    const page = (start: number, n: number, next: number | null) => ({
      collection_id: ID.users,
      entries: Array.from({ length: n }, (_, i) => ({
        id: `01HXACCEPTD${String(start + i).padStart(15, '0')}`,
        parent: ID.users,
        kind: 'Request',
        name: `Entry ${start + i}`,
        description: '',
        method: 'GET',
        url: `https://api.x/${start + i}`,
        examples: [],
      })),
      next,
    });
    await openCollectionDocs({
      handlers: {
        collection_docs: (a: Json) => (a.cursor == null ? page(0, 500, 500) : a.cursor === 500 ? page(500, 500, 1000) : page(1000, 200, null)),
      },
    });
    expect(lastCall('collection_docs')).toMatchObject({ id: ID.users, cursor: null, count: 500 });
    await fireEvent.click(await find('docs-more'));
    await waitFor(() => expect(lastCall('collection_docs').cursor).toBe(500));
    await fireEvent.click(await find('docs-more'));
    await waitFor(() => expect(lastCall('collection_docs').cursor).toBe(1000));
    await waitFor(() => expect(one('docs-more')).toBeNull());
  });

  it('clicking a request opens its tab and clicking an example opens the example', async () => {
    const example = exampleSummary('01HXACCEPTE0000000000000E1', ID.list, 'Success', 200);
    const { docs } = await openCollectionDocs({ examples: { [ID.list]: [example] } });
    const entry = await openPage(ID.list, docs);
    await fireEvent.click(one('docs-example', entry)!);
    await waitFor(() => expect(lastCall('example_open')?.id).toBe(example.id));

    const again = await openCollectionDocs();
    const listEntry = await openPage(ID.list, again.docs);
    await fireEvent.click(listEntry);
    await waitFor(() => expect(tabs().map(tabRequestId)).toContain(ID.list));
  });

  it('an empty collection shows the empty state', async () => {
    const requests = defaultRequests();
    delete requests[ID.stats];
    await bootWorkspace({ requests });
    await contextMenu(await row(ID.admin), 'ctx-collection-docs');
    await find('docs-empty');
  });

  it('an unsaved request description shows the saved text and an unsaved mark', async () => {
    const requests = { ...defaultRequests(), [ID.list]: { ...defaultRequests()[ID.list], description: 'Saved text' } };
    await bootWorkspace({ requests });
    await openRequest(ID.list, true);
    await requestTab('docs');
    const editor = await find('desc-editor');
    await fireEvent.click(one('desc-edit', editor)!);
    await typeInto(await find('desc-input', editor), 'Unsaved text');
    await waitFor(() => expect(callCount('request_edit')).toBeGreaterThan(0));
    await contextMenu(await row(ID.users), 'ctx-collection-docs');
    const docs = await find('collection-docs');
    const entry = await openPage(ID.list, docs);
    // D18: the Markdown renderer loads lazily, so the description renders asynchronously (AC-17.h needs the saved text, not a sync render).
    await waitFor(() => expect(entry.textContent).toContain('Saved text'));
    expect(entry.textContent).not.toContain('Unsaved text');
    expect(one('docs-unsaved', entry) ?? one('docs-unsaved', docs)).not.toBeNull();
  });
});
