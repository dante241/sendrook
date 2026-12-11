// Code snippet dialog and Postman export (AC-14.d, AC-14.e, AC-14.f), driven through the whole app the
// way a user reaches them: the `request-code` command (active request tab) or `ctx-copy-snippet` on a
// request row opens `snippet-dialog`; `ctx-export` ▸ `ctx-export-postman` on a collection/folder row asks
// where to save and exports. The UI only shows what the engine renders and calls IPC (AR-04).
import { fireEvent, waitFor } from '@testing-library/svelte';
import { parse } from 'svelte/compiler';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ID,
  bootWorkspace,
  calls,
  menuIds,
  menuItem,
  one,
  openMenu,
  openRequest,
  row,
  userSettings,
  type Json,
  type World,
} from '../../../../tests/acceptance/harness';
import type { SnippetLang } from '../../bindings';
import { availability, executeCommand } from '../../commands';
import { setLang, tCode } from '../../i18n';
import { notify } from '../../stores/notify';

const picker = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: picker.open, save: picker.save }));

const sources = import.meta.glob('../../../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

/** `SnippetLang::ALL` order (crates/model interop.rs), as serialised in `bindings.ts`. */
const LANGS: SnippetLang[] = [
  'curl',
  'httpie',
  'wget',
  'rust-reqwest',
  'js-fetch',
  'python-requests',
  'go-nethttp',
  'php',
  'java',
  'csharp',
  'swift',
  'kotlin',
];

const WARNING = { code: 'export.credential_masked', args: { location: 'List users' }, message: 'masked' };
const PATH = '/tmp/out/Users.postman_collection.json';

/** Snippet text the engine "renders" for a language: distinct per language. */
const snippetText = (lang: string) => `${lang} snippet for the request`;

async function boot(extra: Record<string, (args: Json) => unknown> = {}, patch: Partial<World> = {}) {
  return bootWorkspace({
    handlers: {
      request_export_snippet: (a: Json) => ({ text: snippetText(a.lang), warnings: [] }),
      collection_export: (a: Json) => ({ path: a.path, bytes: 512, warnings: [WARNING, WARNING, WARNING] }),
      ...extra,
    },
    ...patch,
  });
}

function dialog(): HTMLElement {
  const el = one('snippet-dialog');
  if (!el) throw new Error('snippet-dialog is not open');
  return el;
}

function control(id: string): HTMLElement {
  const el = one(id, dialog());
  if (!el) throw new Error(`no ${id} in snippet-dialog`);
  return el;
}

/** The language options of the sheet's list, in order. */
const langOptions = () => Array.from(dialog().querySelectorAll<HTMLElement>('[role="listbox"] [role="option"]'));
const langOf = (option: HTMLElement) => (option.dataset.testid ?? '').replace(/^snippet-lang-/, '');
/** The language picked in the list: exactly one option is selected. */
function selectedLang(): string {
  const on = langOptions().filter((o) => o.getAttribute('aria-selected') === 'true');
  expect(on).toHaveLength(1);
  return langOf(on[0]);
}
const all = (id: string) => Array.from(document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const settle = () => new Promise((r) => setTimeout(r, 30));

async function expandAll() {
  await executeCommand('expand-all');
}

/** Right-clicks the row and runs the menu entry `id`. */
async function rowMenu(rowId: string, id: string) {
  await expandAll();
  const { menu } = await openMenu(await row(rowId));
  await menuItem(menu, id).action();
}

/** Right-clicks the row and runs `id` from its "Export as" submenu. */
async function exportMenu(rowId: string, id: string) {
  await expandAll();
  const { menu } = await openMenu(await row(rowId));
  const sub = menuItem(menu, 'ctx-export');
  const child = sub.items?.find((i) => 'id' in i && i.id === id);
  if (!child || !('action' in child)) throw new Error(`no ${id} under ctx-export`);
  await child.action();
}

/** Command entry point: opens the request in a tab, then runs `request-code`. */
async function openFromCommand(requestId: string = ID.list) {
  await expandAll();
  await openRequest(requestId);
  await waitFor(() => expect(availability('request-code').enabled).toBe(true), { timeout: 3000 });
  await executeCommand('request-code');
  await waitFor(() => dialog(), { timeout: 3000 });
}

/** Sidebar entry point: Copy as code… on a request row. */
async function openFromRow(requestId: string = ID.list) {
  await rowMenu(requestId, 'ctx-copy-snippet');
  await waitFor(() => dialog(), { timeout: 3000 });
}

async function chooseLang(lang: SnippetLang) {
  await fireEvent.click(control(`snippet-lang-${lang}`));
}

async function closeDialog() {
  await fireEvent.keyDown(window, { key: 'Escape' });
  await waitFor(() => expect(one('snippet-dialog')).toBeNull());
}

beforeEach(() => {
  picker.open.mockReset();
  picker.save.mockReset();
});

afterEach(() => {
  notify.clear();
  setLang('en');
});

describe('ac14_d snippet dialog', () => {
  it('ac14_d_request_code_opens_the_dialog_for_the_active_request', async () => {
    await boot();
    await openFromCommand(ID.list);
    await waitFor(() => expect(calls('request_export_snippet').length).toBeGreaterThan(0));
    const last = calls('request_export_snippet').at(-1) as Json;
    expect(last.id).toBe(ID.list);
    expect(LANGS).toContain(last.lang);
    expect(selectedLang()).toBe(last.lang);
  });

  it('ac14_d_ctx_copy_snippet_opens_the_dialog_for_that_row', async () => {
    await boot();
    await openFromRow(ID.del);
    await waitFor(() => expect(calls('request_export_snippet').length).toBeGreaterThan(0));
    expect((calls('request_export_snippet').at(-1) as Json).id).toBe(ID.del);
  });

  it('ac14_d_ctx_copy_snippet_is_on_request_rows_only', async () => {
    await boot();
    await expandAll();
    expect(menuIds((await openMenu(await row(ID.list))).menu)).toContain('ctx-copy-snippet');
    expect(menuIds((await openMenu(await row(ID.users))).menu)).not.toContain('ctx-copy-snippet');
    expect(menuIds((await openMenu(await row(ID.auth))).menu)).not.toContain('ctx-copy-snippet');
  });

  it('ac14_d_lang_list_has_the_12_languages_in_snippet_lang_order', async () => {
    await boot();
    await openFromCommand();
    expect(langOptions().map(langOf)).toEqual(LANGS);
    // Every option carries a visible label.
    for (const option of langOptions()) expect(option.textContent?.trim()).not.toBe('');
  });

  it('ac14_d_arrow_keys_move_the_selection_and_focus_through_the_list', async () => {
    await boot();
    await openFromCommand(ID.list);
    await chooseLang('curl');
    const list = dialog().querySelector<HTMLElement>('[role="listbox"]')!;
    await fireEvent.keyDown(list, { key: 'ArrowDown' });
    await waitFor(() => expect(selectedLang()).toBe('httpie'));
    await waitFor(() => expect(document.activeElement).toBe(control('snippet-lang-httpie')));
    await fireEvent.keyDown(list, { key: 'End' });
    await waitFor(() => expect(selectedLang()).toBe('kotlin'));
    // The last option stays last: no wrap.
    await fireEvent.keyDown(list, { key: 'ArrowDown' });
    expect(selectedLang()).toBe('kotlin');
    await waitFor(() => expect(calls('request_export_snippet').at(-1)).toEqual({ id: ID.list, lang: 'kotlin', resolve: true }));
    // One Tab stop: only the selected option is reachable with Tab.
    expect(langOptions().filter((o) => o.tabIndex === 0).map(langOf)).toEqual(['kotlin']);
  });

  it('ac14_d_code_shows_one_numbered_line_per_snippet_line', async () => {
    await boot({ request_export_snippet: () => ({ text: 'line one\nline two', warnings: [] }) });
    await openFromCommand();
    const lines = await waitFor(() => {
      const found = Array.from(control('snippet-code').querySelectorAll<HTMLElement>('.cl'));
      expect(found).toHaveLength(2);
      return found;
    });
    expect(lines.map((l) => l.querySelector('.no')?.textContent)).toEqual(['1', '2']);
    expect(lines.map((l) => l.lastElementChild?.textContent)).toEqual(['line one', 'line two']);
  });

  it('ac14_d_done_closes_the_sheet', async () => {
    await boot();
    await openFromCommand();
    await fireEvent.click(control('snippet-done'));
    await waitFor(() => expect(one('snippet-dialog')).toBeNull());
  });

  it('ac14_d_changing_language_renders_the_snippet_for_it', async () => {
    await boot();
    await openFromCommand(ID.list);
    await chooseLang('python-requests');
    await waitFor(() => expect(calls('request_export_snippet')).toContainEqual({ id: ID.list, lang: 'python-requests', resolve: true }));
    await waitFor(() => expect(control('snippet-code').textContent).toContain(snippetText('python-requests')));
  });

  it('resolve_variables_is_sent_with_each_render_and_kept_for_the_session', async () => {
    await boot({ request_export_snippet: (a: Json) => ({ text: `${a.lang} resolve=${a.resolve}`, warnings: [] }) });
    await openFromCommand(ID.list);
    const box = () => control('snippet-resolve') as HTMLInputElement;
    expect(box().checked).toBe(true);
    await waitFor(() => expect(control('snippet-code').textContent).toContain('resolve=true'));
    const lang = (calls('request_export_snippet').at(-1) as Json).lang;
    try {
      await fireEvent.click(box());
      await waitFor(() => expect(calls('request_export_snippet').at(-1)).toEqual({ id: ID.list, lang, resolve: false }));
      await waitFor(() => expect(control('snippet-code').textContent).toContain('resolve=false'));
      await closeDialog();

      await openFromCommand(ID.list);
      expect(box().checked, 'the next dialog keeps the choice').toBe(false);
      await waitFor(() => expect(calls('request_export_snippet').at(-1)).toEqual({ id: ID.list, lang, resolve: false }));
    } finally {
      if (one('snippet-dialog') && !box().checked) await fireEvent.click(box());
    }
    await waitFor(() => expect(calls('request_export_snippet').at(-1)).toEqual({ id: ID.list, lang, resolve: true }));
  });

  it('ac14_d_copy_writes_the_shown_snippet_to_the_clipboard', async () => {
    await boot();
    await openFromCommand(ID.list);
    await chooseLang('go-nethttp');
    await waitFor(() => expect(control('snippet-code').textContent).toContain(snippetText('go-nethttp')));
    const writeText = vi.spyOn(navigator.clipboard, 'writeText');
    await fireEvent.click(control('snippet-copy'));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith(snippetText('go-nethttp')));
  });

  it('ac14_d_each_warning_is_one_snippet_warning_translated_by_code', async () => {
    const warnings = [
      WARNING,
      { code: 'export.header_unsupported', args: { name: 'Host', lang: 'java' }, message: 'skipped' },
    ];
    await boot({ request_export_snippet: () => ({ text: snippetText('curl'), warnings }) });
    await openFromCommand();
    await waitFor(() => expect(all('snippet-warning')).toHaveLength(warnings.length));
    const texts = all('snippet-warning').map((w) => w.textContent ?? '');
    for (const w of warnings) {
      const translated = tCode(w.code, w.args);
      expect(translated).not.toBe(w.code);
      expect(texts.some((text) => text.includes(translated))).toBe(true);
    }
  });

  it('ac14_d_reopening_the_dialog_keeps_the_last_language', async () => {
    await boot();
    await openFromCommand(ID.list);
    await chooseLang('kotlin');
    await waitFor(() => expect(calls('request_export_snippet')).toContainEqual({ id: ID.list, lang: 'kotlin', resolve: true }));
    await closeDialog();
    await openFromRow(ID.del);
    await waitFor(() => expect(calls('request_export_snippet').at(-1)).toEqual({ id: ID.del, lang: 'kotlin', resolve: true }));
    expect(selectedLang()).toBe('kotlin');
  });
});

describe('ac14_e export to Postman', () => {
  for (const [name, id, stem] of [
    ['collection', ID.users, 'users'],
    ['folder', ID.auth, 'auth'],
  ] as const) {
    it(`ac14_e_ctx_export_postman_on_a_${name}_saves_then_exports_it`, async () => {
      picker.save.mockResolvedValue(PATH);
      await boot();
      await exportMenu(id, 'ctx-export-postman');
      await waitFor(() => expect(calls('collection_export')).toHaveLength(1));
      expect(picker.save).toHaveBeenCalledTimes(1);
      expect(picker.save.mock.calls[0][0]).toMatchObject({ defaultPath: `${stem}.postman_collection.json` });
      expect(calls('collection_export')).toEqual([{ id, format: 'postman', path: PATH }]);
    });
  }

  it('ac14_e_ctx_export_is_on_collection_and_folder_rows_only', async () => {
    await boot();
    await expandAll();
    expect(menuIds((await openMenu(await row(ID.users))).menu)).toContain('ctx-export');
    expect(menuIds((await openMenu(await row(ID.auth))).menu)).toContain('ctx-export');
    expect(menuIds((await openMenu(await row(ID.list))).menu)).not.toContain('ctx-export');
  });

  it('ac14_e_success_status_message_reports_the_warning_count', async () => {
    picker.save.mockResolvedValue(PATH);
    await boot();
    await exportMenu(ID.users, 'ctx-export-postman');
    await waitFor(() => expect(calls('collection_export')).toHaveLength(1));
    // The engine answered three warnings; the status message says how many.
    await waitFor(() => expect(all('status-message').at(-1)?.textContent).toContain('3'));
    expect(get(notify.errors).length > 0).toBe(false);
  });

  it('ac14_e_cancelling_the_save_dialog_does_not_export', async () => {
    picker.save.mockResolvedValue(null);
    await boot();
    await exportMenu(ID.users, 'ctx-export-postman');
    await waitFor(() => expect(picker.save).toHaveBeenCalledTimes(1));
    await settle();
    expect(calls('collection_export')).toEqual([]);
  });

  it('ac14_e_ctx_copy_curl_still_copies_via_request_export_snippet_curl', async () => {
    await boot();
    const writeText = vi.spyOn(navigator.clipboard, 'writeText');
    await rowMenu(ID.list, 'ctx-copy-curl');
    await waitFor(() => expect(calls('request_export_snippet')).toContainEqual({ id: ID.list, lang: 'curl', resolve: true }));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith(snippetText('curl')));
  });
});

describe('ac14_f strings are Fluent in en and vi', () => {
  /** Message ids of `language` whose screen part is `export` (AR-122 `<screen>-<part>-<meaning>`). */
  function exportIds(language: string): string[] {
    const ids = new Set<string>();
    for (const [path, text] of Object.entries(sources)) {
      if (path.split('/').at(-2) !== language) continue;
      for (const m of text.matchAll(/^(export-[\w-]+)\s*=/gm)) ids.add(m[1]);
    }
    return [...ids].sort();
  }

  it('ac14_f_export_keys_are_the_same_in_en_and_vi', () => {
    expect(exportIds('en').length).toBeGreaterThan(0);
    expect(exportIds('vi')).toEqual(exportIds('en'));
  });

  it('ac14_f_switching_to_vietnamese_changes_the_dialog_text', async () => {
    const read = () => dialog().textContent ?? '';
    await boot();
    await openFromCommand();
    const english = read();
    await boot({}, { settings: userSettings({ language: 'vi' }) });
    await openFromCommand();
    const vietnamese = read();
    expect(vietnamese).not.toBe(english);
  });
});

// AC-14.f, applied to CodeSnippetDialog.svelte alone: the same rules as `i18n/no-hardcoded.test.ts` (no
// visible literal text) and `styles/no-hardcoded-style.test.ts` (colours and sizes only via defined
// `var(--…)` tokens). Neither guard exports its rule, so the core of each is replicated here.
const dialogSource = Object.values(
  import.meta.glob('./CodeSnippetDialog.svelte', { query: '?raw', import: 'default', eager: true }) as Record<string, string>,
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

describe('ac14_f snippet dialog guards', () => {
  it('ac14_f_snippet_dialog_has_no_hardcoded_text', () => {
    expect(dialogSource, 'CodeSnippetDialog.svelte').toBeTypeOf('string');
    expect(textViolations(dialogSource)).toEqual([]);
  });

  it('ac14_f_snippet_dialog_styles_use_tokens_only', () => {
    expect(dialogSource, 'CodeSnippetDialog.svelte').toBeTypeOf('string');
    const known = new Set([...[...tokensCss.matchAll(/(--[\w-]+)\s*:/g)].map((m) => m[1]), ...RUNTIME_VARIABLES]);
    const found: string[] = [];
    for (const { property, value } of declarations(dialogSource)) {
      if (hardCoded(property, value)) found.push(`${property}: ${value}`);
      for (const [, name] of value.matchAll(/var\(\s*(--[\w-]+)/g)) if (!known.has(name)) found.push(`undefined ${name}`);
    }
    expect(found).toEqual([]);
  });
});
