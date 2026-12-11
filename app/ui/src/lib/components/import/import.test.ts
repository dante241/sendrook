// Import dialog (AC-14.b, AC-14.c, AC-14.f), driven through the whole app the way a user reaches it:
// the `import-open` palette command (parent = workspace) or `ctx-import` on a collection/folder row
// (parent = that row). The dialog only shows what the engine previews and calls IPC (AR-04).
import { fireEvent, waitFor } from '@testing-library/svelte';
import { parse } from 'svelte/compiler';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ID,
  bootWorkspace,
  calls,
  defaultRequests,
  envSnapshot,
  errorInfo,
  menuItem,
  one,
  openMenu,
  row,
  treeOf,
  userSettings,
  type Json,
  type World,
} from '../../../../tests/acceptance/harness';
import { availability, executeCommand } from '../../commands';
import { setLang, tCode } from '../../i18n';
import { env } from '../../stores/env';
import { notify } from '../../stores/notify';

const picker = vi.hoisted(() => ({ open: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: picker.open, save: vi.fn(async () => null) }));

const sources = import.meta.glob('../../../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const PREVIEW_ID = '01HXIMPRTP0000000000000P01';
const CREATED = ['01HXIMPRTC0000000000000C02', '01HXIMPRTR0000000000000R01'];
const ENV_CREATED = ['01HXIMPRTE0000000000000E01'];
const FILE = '/tmp/shop.postman_collection.json';
const CURL = "curl -X GET 'https://api.x/products'";
const VARS_REVISION = 4;

const WARNINGS: { code: string; args: Record<string, string>; message: string }[] = [
  { code: 'import.script_kept', args: { location: 'Shop/Login' }, message: 'scripts kept' },
  { code: 'import.auth_unsupported', args: { location: 'Shop/Pay', kind: 'hawk' }, message: 'auth skipped' },
];

const item = (key: string, kind: string, name: string, patch: Json = {}): Json => ({
  key,
  kind,
  name,
  rename: null,
  folders: 0,
  requests: 0,
  variables: 0,
  included_default: true,
  ...patch,
});

/** Keys of the previewed items, in row order (all included by default). */
const INCLUDE = ['i-shop', 'i-dev', 'i-stage', 'i-prod'];

/** A batch of one Postman collection (Shop: 2 folders, 6 requests) with three environments. */
const PREVIEW = {
  id: PREVIEW_ID,
  inputs: 1,
  sources: [
    {
      path: FILE,
      name: 'shop.postman_collection.json',
      files: 1,
      format: 'postman_collection',
      error: null,
      items: [
        item('i-shop', 'collection', 'Shop', { folders: 2, requests: 6 }),
        item('i-dev', 'environment', 'dev', { variables: 1 }),
        item('i-stage', 'environment', 'stage', { variables: 1 }),
        item('i-prod', 'environment', 'prod', { variables: 1 }),
      ],
      examples: 5,
      scripts: 0,
      secrets: 0,
      warnings: WARNINGS,
    },
  ],
  secret_names: [],
  warnings: [],
};

/** Commit report; its tree is the default workspace tree, so the sidebar stays as it was. */
const report = (environments: string[] = ENV_CREATED): Json => ({
  created: CREATED,
  environments,
  tree: treeOf(defaultRequests()),
  warnings: [],
});

/** Boots the app on the default workspace with the import commands answered (and `extra` on top). */
async function boot(extra: Record<string, (args: Json) => unknown> = {}, patch: Partial<World> = {}) {
  return bootWorkspace({
    envSnapshot: envSnapshot({ revision: VARS_REVISION }),
    handlers: {
      import_preview_paths: () => PREVIEW,
      import_preview_text: () => PREVIEW,
      import_commit: () => report(),
      ...extra,
    },
    ...patch,
  });
}

function dialog(): HTMLElement {
  const el = one('import-dialog');
  if (!el) throw new Error('import-dialog is not open');
  return el;
}

function control(id: string): HTMLElement {
  const el = one(id, dialog());
  if (!el) throw new Error(`no ${id} in import-dialog`);
  return el;
}

const all = (id: string) => Array.from(document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const settle = () => new Promise((r) => setTimeout(r, 30));

/** Palette entry point: runs `import-open` once it is available. */
async function openFromPalette() {
  await waitFor(() => expect(availability('import-open').enabled).toBe(true), { timeout: 3000 });
  await executeCommand('import-open');
  await waitFor(() => dialog(), { timeout: 3000 });
}

/** Sidebar entry point: right-click the row, choose Import…. */
async function openFromRow(id: string) {
  await executeCommand('expand-all');
  const { menu } = await openMenu(await row(id));
  await menuItem(menu, 'ctx-import').action();
  await waitFor(() => dialog(), { timeout: 3000 });
}

async function pasteAndPreview(text = CURL) {
  await fireEvent.input(control('import-text'), { target: { value: text } });
  await fireEvent.click(control('import-preview-text'));
}

async function commitEnabled(): Promise<HTMLButtonElement> {
  return waitFor(() => {
    const commit = control('import-commit') as HTMLButtonElement;
    expect(commit.disabled).toBe(false);
    return commit;
  });
}

beforeEach(() => {
  picker.open.mockReset();
});

afterEach(() => {
  notify.clear();
  setLang('en');
});

// Runs first on purpose: the env store is module state, and only here has nothing read env_list yet.
describe('ac14_b expected vars revision', () => {
  it('ac14_b_null_env_snapshot_loads_env_list_before_commit', async () => {
    const order: string[] = [];
    let envCalls = 0;
    await boot({
      env_list: () => {
        order.push('env_list');
        envCalls += 1;
        // The boot-time read fails, so the snapshot is still null when the dialog commits.
        if (envCalls === 1) throw errorInfo('io.read');
        return envSnapshot({ revision: 11 });
      },
      import_commit: () => {
        order.push('import_commit');
        return report([]);
      },
    });
    await waitFor(() => expect(envCalls).toBe(1));
    await openFromPalette();
    await pasteAndPreview();
    const commit = await commitEnabled();
    expect(get(env.snapshot), 'precondition: no env snapshot loaded').toBeNull();
    await fireEvent.click(commit);
    await waitFor(() => expect(calls('import_commit')).toHaveLength(1));
    expect(order.lastIndexOf('env_list')).toBeGreaterThan(0);
    expect(order.lastIndexOf('env_list')).toBeLessThan(order.indexOf('import_commit'));
    expect(calls('import_commit')[0]).toMatchObject({ expectedVarsRevision: 11 });
  });
});

describe('ac14_b entry points and parent', () => {
  it('ac14_b_palette_import_commits_once_into_the_workspace', async () => {
    await boot();
    await openFromPalette();
    await pasteAndPreview();
    await fireEvent.click(await commitEnabled());
    await waitFor(() => expect(calls('import_commit')).toHaveLength(1));
    await settle();
    expect(calls('import_commit')).toEqual([
      { id: PREVIEW_ID, parent: 'Workspace', include: INCLUDE, expectedVarsRevision: VARS_REVISION },
    ]);
  });

  for (const [name, id, parent] of [
    ['collection', ID.users, { Collection: ID.users }],
    ['folder', ID.auth, { Folder: ID.auth }],
  ] as const) {
    it(`ac14_b_ctx_import_on_a_${name}_commits_into_that_row`, async () => {
      await boot();
      await openFromRow(id);
      await pasteAndPreview();
      await fireEvent.click(await commitEnabled());
      await waitFor(() => expect(calls('import_commit')).toHaveLength(1));
      await settle();
      expect(calls('import_commit')).toEqual([{ id: PREVIEW_ID, parent, include: INCLUDE, expectedVarsRevision: VARS_REVISION }]);
    });
  }
});

describe('ac14_b preview from a file', () => {
  it('ac14_b_pick_opens_the_file_dialog_then_previews_the_chosen_path', async () => {
    picker.open.mockResolvedValue(FILE);
    await boot();
    await openFromPalette();
    await fireEvent.click(control('import-pick'));
    await waitFor(() => expect(calls('import_preview_paths')).toEqual([{ paths: [FILE] }]));
    expect(picker.open).toHaveBeenCalledTimes(1);
  });

  it('ac14_b_each_previewed_item_is_a_row_with_its_requests', async () => {
    picker.open.mockResolvedValue(FILE);
    await boot();
    await openFromPalette();
    await fireEvent.click(control('import-pick'));
    await waitFor(() => expect(all('import-row').map((r) => r.dataset.key)).toEqual(INCLUDE));
    expect(all('import-row-requests')[0].textContent).toContain('6');
    expect(all('import-row-name')[0].textContent).toContain('Shop');
  });

  it('ac14_b_each_warning_is_one_import_warning_translated_by_code', async () => {
    picker.open.mockResolvedValue(FILE);
    await boot();
    await openFromPalette();
    await fireEvent.click(control('import-pick'));
    await waitFor(() => expect(all('import-warning')).toHaveLength(WARNINGS.length));
    const texts = all('import-warning').map((w) => w.textContent ?? '');
    for (const w of WARNINGS) {
      const translated = tCode(w.code, w.args);
      expect(translated).not.toBe(w.code);
      expect(texts.some((text) => text.includes(translated))).toBe(true);
    }
  });
});

describe('ac14_b preview from pasted text', () => {
  it('ac14_b_paste_and_preview_text_calls_import_preview_text', async () => {
    await boot();
    await openFromPalette();
    await pasteAndPreview(CURL);
    await waitFor(() => expect(calls('import_preview_text')).toEqual([{ text: CURL }]));
    await waitFor(() => expect(all('import-row-requests')[0]?.textContent).toContain('6'));
  });
});

describe('ac14_b commit and undo', () => {
  it('ac14_b_commit_offers_undo_that_deletes_only_the_created_ids', async () => {
    await boot();
    await openFromPalette();
    await pasteAndPreview();
    await fireEvent.click(await commitEnabled());
    const undo = await waitFor(() => {
      const el = one('status-message-undo');
      if (!el) throw new Error('no status-message-undo');
      return el;
    });
    expect(calls('item_delete')).toEqual([]);
    await fireEvent.click(undo);
    await waitFor(() => expect(calls('item_delete')).toHaveLength(1));
    await settle();
    // Environments the import created are kept: Undo deletes exactly `created`, nothing else.
    expect(calls('item_delete')).toEqual([{ ids: CREATED }]);
  });

  it('ac14_b_stale_vars_revision_reloads_env_and_reports_without_recommitting', async () => {
    await boot({
      import_commit: () => {
        throw errorInfo('vars.stale_revision');
      },
    });
    await openFromPalette();
    await waitFor(() => expect(calls('env_list').length).toBeGreaterThan(0));
    await settle();
    const loadsBefore = calls('env_list').length;
    await pasteAndPreview();
    await fireEvent.click(await commitEnabled());
    await waitFor(() => expect(calls('env_list').length).toBeGreaterThan(loadsBefore));
    await waitFor(() => expect(document.body.textContent).toContain(tCode('vars.stale_revision')));
    await settle();
    expect(calls('import_commit')).toHaveLength(1);
  });
});

describe('ac14_c edges', () => {
  it('ac14_c_preview_error_shows_translated_message_and_disables_commit', async () => {
    let fail = false;
    await boot({
      import_preview_text: () => {
        if (fail) throw errorInfo('import.json', { line: '3', column: '7' });
        return PREVIEW;
      },
    });
    await openFromPalette();
    await pasteAndPreview();
    await commitEnabled();
    // Review has no way back (artboard): close the sheet and paste something else in a new one.
    await fireEvent.click(control('import-cancel'));
    await waitFor(() => expect(one('import-dialog')).toBeNull());
    await openFromPalette();
    fail = true;
    await pasteAndPreview('{ broken');
    const translated = tCode('import.json', { line: '3', column: '7' });
    expect(translated).not.toBe('import.json');
    await waitFor(() => expect(document.body.textContent).toContain(translated));
    expect((control('import-commit') as HTMLButtonElement).disabled).toBe(true);
  });

  it('ac14_c_cancel_closes_the_dialog_without_import_commit', async () => {
    await boot();
    await openFromPalette();
    await pasteAndPreview();
    await commitEnabled();
    await fireEvent.click(control('import-cancel'));
    await waitFor(() => expect(one('import-dialog')).toBeNull());
    await settle();
    expect(calls('import_commit')).toEqual([]);
  });
});

describe('ac14_f strings are Fluent in en and vi', () => {
  /** Message ids of `language` whose screen part is `import` (AR-122 `<screen>-<part>-<meaning>`). */
  function importIds(language: string): string[] {
    const ids = new Set<string>();
    for (const [path, text] of Object.entries(sources)) {
      if (path.split('/').at(-2) !== language) continue;
      for (const m of text.matchAll(/^(import-[\w-]+)\s*=/gm)) ids.add(m[1]);
    }
    return [...ids].sort();
  }

  it('ac14_f_import_keys_are_the_same_in_en_and_vi', () => {
    expect(importIds('en').length).toBeGreaterThan(0);
    expect(importIds('vi')).toEqual(importIds('en'));
  });

  it('ac14_f_switching_to_vietnamese_changes_the_dialog_text', async () => {
    const CONTROLS = ['import-pick', 'import-preview-text', 'import-commit', 'import-cancel'];
    const read = () => ({
      whole: dialog().textContent ?? '',
      controls: CONTROLS.map((id) => (control(id).textContent ?? '').trim()),
    });
    await boot();
    await openFromPalette();
    const english = read();
    await boot({}, { settings: userSettings({ language: 'vi' }) });
    await openFromPalette();
    const vietnamese = read();
    for (const text of [...english.controls, ...vietnamese.controls]) expect(text).not.toBe('');
    expect(vietnamese.whole).not.toBe(english.whole);
    expect(vietnamese.controls).not.toEqual(english.controls);
  });
});

// AC-14.f, applied to ImportDialog.svelte alone: the same rules as `i18n/no-hardcoded.test.ts` (no
// visible literal text) and `styles/no-hardcoded-style.test.ts` (colours and sizes only via defined
// `var(--…)` tokens). Neither guard exports its rule, so the core of each is replicated here.
const dialogSource = Object.values(
  import.meta.glob('./ImportDialog.svelte', { query: '?raw', import: 'default', eager: true }) as Record<string, string>,
)[0];
// Vitest blanks CSS imports (even `?raw`), so the token sheet is read from disk (cwd = app/ui), as the guard does.
const nodeProcess = (globalThis as unknown as { process: { cwd(): string; getBuiltinModule(id: string): unknown } }).process;
const nodeFs = nodeProcess.getBuiltinModule('node:fs') as { readFileSync(path: string, encoding: 'utf8'): string };
const tokensCss = nodeFs.readFileSync(`${nodeProcess.cwd()}/src/lib/styles/tokens.css`, 'utf8');

type AstNode = { type?: string; start?: number; [key: string]: unknown };

const TEXT_ATTRIBUTES = new Set(['title', 'placeholder', 'aria-label', 'alt', 'label']);

function literalText(node: AstNode): string | null {
  if (node.type === 'Text') return String(node.data);
  if (node.type === 'ExpressionTag') {
    const expr = node.expression as AstNode;
    if (expr.type === 'Literal' && typeof expr.value === 'string') return expr.value;
    if (expr.type === 'TemplateLiteral' && (expr.expressions as unknown[]).length === 0) {
      return (expr.quasis as { value: { cooked: string } }[]).map((q) => q.value.cooked).join('');
    }
  }
  return null;
}

function textViolations(source: string): string[] {
  const found: string[] = [];
  const report = (node: AstNode, what: string) => {
    const text = literalText(node);
    if (text !== null && /\p{L}/u.test(text)) found.push(`${what}${JSON.stringify(text.trim())}`);
  };
  const walk = (value: unknown): void => {
    if (Array.isArray(value)) return value.forEach(walk);
    if (!value || typeof value !== 'object') return;
    const node = value as AstNode;
    if (node.type === 'Text' || node.type === 'ExpressionTag') report(node, '');
    for (const [key, child] of Object.entries(node)) {
      if (key === 'attributes') {
        for (const attr of child as AstNode[]) {
          if (attr.type !== 'Attribute' || !TEXT_ATTRIBUTES.has(String(attr.name))) continue;
          const parts = Array.isArray(attr.value) ? attr.value : [attr.value];
          for (const part of parts as AstNode[]) if (part && typeof part === 'object') report(part, `${attr.name}=`);
        }
      } else if (key !== 'expression' && key !== 'metadata') {
        walk(child);
      }
    }
  };
  walk(parse(source, { modern: true }).fragment);
  return found;
}

// prettier-ignore
const NAMED_COLORS = new Set([
  'aliceblue', 'antiquewhite', 'aqua', 'aquamarine', 'azure', 'beige', 'bisque', 'black', 'blanchedalmond', 'blue',
  'blueviolet', 'brown', 'burlywood', 'cadetblue', 'chartreuse', 'chocolate', 'coral', 'cornflowerblue', 'cornsilk',
  'crimson', 'cyan', 'darkblue', 'darkcyan', 'darkgoldenrod', 'darkgray', 'darkgreen', 'darkgrey', 'darkkhaki',
  'darkmagenta', 'darkolivegreen', 'darkorange', 'darkorchid', 'darkred', 'darksalmon', 'darkseagreen',
  'darkslateblue', 'darkslategray', 'darkslategrey', 'darkturquoise', 'darkviolet', 'deeppink', 'deepskyblue',
  'dimgray', 'dimgrey', 'dodgerblue', 'firebrick', 'floralwhite', 'forestgreen', 'fuchsia', 'gainsboro',
  'ghostwhite', 'gold', 'goldenrod', 'gray', 'green', 'greenyellow', 'grey', 'honeydew', 'hotpink', 'indianred',
  'indigo', 'ivory', 'khaki', 'lavender', 'lavenderblush', 'lawngreen', 'lemonchiffon', 'lightblue', 'lightcoral',
  'lightcyan', 'lightgoldenrodyellow', 'lightgray', 'lightgreen', 'lightgrey', 'lightpink', 'lightsalmon',
  'lightseagreen', 'lightskyblue', 'lightslategray', 'lightslategrey', 'lightsteelblue', 'lightyellow', 'lime',
  'limegreen', 'linen', 'magenta', 'maroon', 'mediumaquamarine', 'mediumblue', 'mediumorchid', 'mediumpurple',
  'mediumseagreen', 'mediumslateblue', 'mediumspringgreen', 'mediumturquoise', 'mediumvioletred', 'midnightblue',
  'mintcream', 'mistyrose', 'moccasin', 'navajowhite', 'navy', 'oldlace', 'olive', 'olivedrab', 'orange',
  'orangered', 'orchid', 'palegoldenrod', 'palegreen', 'paleturquoise', 'palevioletred', 'papayawhip', 'peachpuff',
  'peru', 'pink', 'plum', 'powderblue', 'purple', 'rebeccapurple', 'red', 'rosybrown', 'royalblue', 'saddlebrown',
  'salmon', 'sandybrown', 'seagreen', 'seashell', 'sienna', 'silver', 'skyblue', 'slateblue', 'slategray',
  'slategrey', 'snow', 'springgreen', 'steelblue', 'tan', 'teal', 'thistle', 'tomato', 'turquoise', 'violet',
  'wheat', 'white', 'whitesmoke', 'yellow', 'yellowgreen',
]);
const TOKEN_REF = /var\(\s*(--[\w-]+)\s*\)/g;
const COLOR_FUNCTION = /(?<![\w-])(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color)\(/i;
const HEX_COLOR = /#[0-9a-f]{3,8}\b/i;
const LENGTH = /(?<![\w.#-])-?(\d+\.?\d*|\.\d+)(px|rem|em|ch)\b/gi;
const DURATION = /(?<![\w.#-])(\d+\.?\d*|\.\d+)m?s\b/i;
const FONT_PROPERTIES = new Set(['font', 'font-family', 'font-size', 'font-weight', 'line-height']);
const GLOBAL_KEYWORDS = new Set(['inherit', 'initial', 'unset', 'revert']);
const RUNTIME_VARIABLES = ['--editor-font', '--editor-font-size', '--ui-zoom'];

const withoutTokens = (value: string) => value.replace(/"[^"]*"|'[^']*'/g, ' ').replace(TOKEN_REF, ' ');
const leftovers = (value: string, allowed: Set<string>) =>
  withoutTokens(value)
    .split(/[\s,/]+/)
    .filter((word) => word && !allowed.has(word.toLowerCase()));

function hardCoded(property: string, value: string): boolean {
  const p = property.toLowerCase();
  const bare = withoutTokens(value);
  if (p.startsWith('--')) return true;
  if (HEX_COLOR.test(bare) || COLOR_FUNCTION.test(bare)) return true;
  if ((bare.match(/[a-z]+/gi) ?? []).some((word) => NAMED_COLORS.has(word.toLowerCase()))) return true;
  if (p === 'cursor' && /\bpointer\b/i.test(value)) return true;
  if (FONT_PROPERTIES.has(p)) return /["']/.test(value) || leftovers(value, GLOBAL_KEYWORDS).length > 0;
  if (/radius$/.test(p) || p === 'box-shadow') {
    return leftovers(value, new Set([...GLOBAL_KEYWORDS, 'none', '0', 'inset'])).length > 0;
  }
  if (/^(transition|animation)/.test(p) && DURATION.test(bare)) return true;
  for (const [match, number] of bare.matchAll(LENGTH)) {
    if (Number(number) === 0) continue;
    if (/^(border|outline)/.test(p) && match === '1px') continue;
    return true;
  }
  return false;
}

/** `property: value` pairs of the `<style>` block and of `style="…"` attributes (static text only). */
function declarations(source: string): { property: string; value: string }[] {
  const ast = parse(source, { modern: true });
  const css = ast.css ? source.slice(ast.css.content.start, ast.css.content.end) : '';
  const texts = [...css.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/\{([^{}]*)\}/g)].map((m) => m[1]);
  for (const m of source.matchAll(/\sstyle="([^"]*)"/g)) texts.push(m[1].replace(/\{[^}]*\}/g, ''));
  return texts.flatMap((text) =>
    text.split(';').flatMap((decl) => {
      const colon = decl.indexOf(':');
      return colon < 0 ? [] : [{ property: decl.slice(0, colon).trim(), value: decl.slice(colon + 1).replace(/!important/i, '').trim() }];
    }),
  );
}

describe('ac14_f import dialog guards', () => {
  it('ac14_f_import_dialog_has_no_hardcoded_text', () => {
    expect(dialogSource, 'ImportDialog.svelte').toBeTypeOf('string');
    expect(textViolations(dialogSource)).toEqual([]);
  });

  it('ac14_f_import_dialog_styles_use_tokens_only', () => {
    expect(dialogSource, 'ImportDialog.svelte').toBeTypeOf('string');
    const known = new Set([...[...tokensCss.matchAll(/(--[\w-]+)\s*:/g)].map((m) => m[1]), ...RUNTIME_VARIABLES]);
    const found: string[] = [];
    for (const { property, value } of declarations(dialogSource)) {
      if (hardCoded(property, value)) found.push(`${property}: ${value}`);
      for (const [, name] of value.matchAll(/var\(\s*(--[\w-]+)/g)) if (!known.has(name)) found.push(`undefined ${name}`);
    }
    expect(found).toEqual([]);
  });
});
