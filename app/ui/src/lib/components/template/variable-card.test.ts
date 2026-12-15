import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { afterEach, describe, expect, it } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { Environment, Variable, VariableContext, VariableInfo } from '../../bindings';
import { variableExtensions } from '../../cm/variables';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import { suggestVariableName } from '../../env-add';
import { setLang, t } from '../../i18n';
import { env } from '../../stores/env';
import { tokenizeTemplate } from '../../template-tokens';
import VariableCard from './VariableCard.svelte';

const REQ = '01HXVARCARD00000000000000R';
const DEV = '01HXVARCARD0000000000ENVD1';
const SENTINEL = 'SECRET-sentinel-Ω';

type World = { active?: string | null; envVars?: Variable[]; globals?: Variable[]; vars?: VariableInfo[] };

/** Workspace with environment `dev` (green) and Globals; `env_save` / `globals_set` answer the new snapshot. */
async function world(w: World = {}) {
  let snap = {
    environments: [{ id: DEV, name: 'dev', color: 'green', variables: w.envVars ?? [{ key: 'host', value: 'api.dev' }] }] as Environment[],
    globals: w.globals ?? [],
    active: w.active === undefined ? DEV : w.active,
    revision: 3,
    local: {},
  };
  const ctx: VariableContext = { request_id: REQ, revision: 1, variables: w.vars ?? [], requests: [], issues: [] };
  mockCommands({
    env_list: () => snap,
    env_save: (a) => (snap = { ...snap, revision: snap.revision + 1, environments: [a.environment] }),
    globals_set: (a) => (snap = { ...snap, revision: snap.revision + 1, globals: a.variables }),
    vars_context: () => ctx,
  });
  await env.load();
  return ctx;
}

const tok = (text: string) => tokenizeTemplate(text)[0];
const info = (name: string, layer: VariableInfo['layer'], value: string | null, more: Partial<VariableInfo> = {}): VariableInfo => ({
  name,
  layer,
  value,
  prompt: false,
  secret: false,
  ...more,
});

function card(context: VariableContext, props: Record<string, unknown>) {
  return render(VariableCard, { props: { requestId: REQ, context, ...props } });
}

afterEach(() => {
  cleanup();
  setLang('en');
  document.body.innerHTML = '';
});

describe('variable card: a defined variable', () => {
  it('shows the value and the active environment it comes from; Enter saves an edit into it', async () => {
    const ctx = await world({ vars: [info('host', 'environment', 'api.dev')] });
    const { getByTestId } = card(ctx, { token: tok('{{host}}') });
    const field = getByTestId('var-card-value-input') as HTMLInputElement;
    expect(field.value).toBe('api.dev');
    expect(getByTestId('var-card-source').textContent).toContain('dev');
    expect(getByTestId('var-card-source').querySelector('.env-green')).not.toBeNull();

    await fireEvent.input(field, { target: { value: 'api.prod' } });
    await fireEvent.keyDown(field, { key: 'Enter' });
    await waitFor(() => expect(calls('env_save')).toHaveLength(1));
    const saved = (calls('env_save')[0] as { environment: Environment }).environment;
    expect(saved.id).toBe(DEV);
    expect(saved.variables).toEqual([{ key: 'host', value: 'api.prod' }]);
    await waitFor(() => expect(calls('vars_context').length).toBeGreaterThan(0));
  });

  it('Escape drops an edit without saving', async () => {
    const ctx = await world({ vars: [info('host', 'environment', 'api.dev')] });
    const { getByTestId } = card(ctx, { token: tok('{{host}}') });
    const field = getByTestId('var-card-value-input') as HTMLInputElement;
    await fireEvent.input(field, { target: { value: 'typo' } });
    await fireEvent.keyDown(field, { key: 'Escape' });
    expect(field.value).toBe('api.dev');
    expect(calls('env_save')).toHaveLength(0);
  });

  it('a collection variable is shown read-only with its source', async () => {
    const ctx = await world({ vars: [info('page', 'collection', '7')] });
    const { getByTestId, queryByTestId } = card(ctx, { token: tok('{{page}}') });
    expect(getByTestId('var-card-value').textContent).toBe('7');
    expect(getByTestId('var-card-source').textContent).toContain(t('var-card-layer-collection'));
    expect(queryByTestId('var-card-value-input')).toBeNull();
  });

  it('a secret variable shows its label, never the value, in en and vi', async () => {
    const ctx = await world({ vars: [info('token', 'environment', SENTINEL, { secret: true })] });
    const en = card(ctx, { token: tok('{{token}}') });
    const label = en.getByTestId('var-card').textContent ?? '';
    expect(label.toLowerCase()).toContain('secret');
    expect(document.body.outerHTML).not.toContain(SENTINEL);
    expect(en.queryByTestId('var-card-value-input')).toBeNull();
    cleanup();
    setLang('vi');
    const vi = card(ctx, { token: tok('{{token}}') });
    expect(vi.getByTestId('var-card').textContent).not.toBe(label);
    expect(document.body.outerHTML).not.toContain(SENTINEL);
  });

  it('process.env tokens explain where the value comes from without showing one', async () => {
    const ctx = await world({ vars: [info('HOME', 'global', '/home/secret-user')] });
    const { getByTestId } = card(ctx, { token: tok('{{process.env.HOME}}') });
    expect(getByTestId('var-card').textContent).toContain(t('var-card-env'));
    expect(document.body.outerHTML).not.toContain('/home/secret-user');
  });
});

describe('variable card: an undefined variable', () => {
  it('adds it with the typed value to the active environment', async () => {
    const ctx = await world();
    const { getByTestId } = card(ctx, { token: tok('{{token}}') });
    expect(getByTestId('var-card-undefined')).toBeTruthy();
    await waitFor(() => expect(getByTestId('var-card-scope').textContent).toContain('dev'));
    await fireEvent.input(getByTestId('var-card-value-input'), { target: { value: 'abc' } });
    await fireEvent.click(getByTestId('var-card-add'));
    await waitFor(() => expect(calls('env_save')).toHaveLength(1));
    const saved = (calls('env_save')[0] as { environment: Environment }).environment;
    expect(saved.variables).toEqual([
      { key: 'host', value: 'api.dev' },
      { key: 'token', value: 'abc' },
    ]);
    expect(calls('globals_set')).toHaveLength(0);
  });

  it('adds it to Globals when no environment is active', async () => {
    const ctx = await world({ active: null, globals: [{ key: 'a', value: '1' }] });
    const { getByTestId } = card(ctx, { token: tok('{{token}}') });
    await waitFor(() => expect(getByTestId('var-card-scope').textContent).toContain(t('env-globals')));
    await fireEvent.input(getByTestId('var-card-value-input'), { target: { value: 'abc' } });
    await fireEvent.click(getByTestId('var-card-add'));
    await waitFor(() => expect(calls('globals_set')).toHaveLength(1));
    expect((calls('globals_set')[0] as { variables: Variable[] }).variables).toEqual([
      { key: 'a', value: '1' },
      { key: 'token', value: 'abc' },
    ]);
    expect(calls('env_save')).toHaveLength(0);
  });

  it('a name already in the scope (e.g. disabled) gets the new value instead of a second row', async () => {
    const ctx = await world({ envVars: [{ key: 'token', value: 'old', enabled: false }] });
    const { getByTestId } = card(ctx, { token: tok('{{token}}') });
    await fireEvent.input(getByTestId('var-card-value-input'), { target: { value: 'new' } });
    await fireEvent.click(getByTestId('var-card-add'));
    await waitFor(() => expect(calls('env_save')).toHaveLength(1));
    expect((calls('env_save')[0] as { environment: Environment }).environment.variables).toEqual([
      { key: 'token', value: 'new', enabled: true },
    ]);
  });
});

describe('variable card: selected text', () => {
  it('suggests a name for the text', () => {
    expect(suggestVariableName('https://api.example.com/v1')).toBe('base_url');
    expect(suggestVariableName('Client Id')).toBe('client_id');
    expect(suggestVariableName('9f8e7d6c5b4a39281706f5e4d3c2b1a0')).toBe('');
    expect(suggestVariableName('12345')).toBe('');
  });

  it('adds the selection under the typed name and asks the host to replace it', async () => {
    const ctx = await world();
    const replaced: string[] = [];
    const { getByTestId } = card(ctx, { selection: 'secret-ish text', onreplace: (n: string) => replaced.push(n) });
    expect(getByTestId('var-card-preview').textContent).toBe('secret-ish text');
    const name = getByTestId('var-card-name') as HTMLInputElement;
    expect(name.value).toBe('secret_ish_text');
    await fireEvent.input(name, { target: { value: 'label' } });
    await fireEvent.click(getByTestId('var-card-add'));
    await waitFor(() => expect(replaced).toEqual(['label']));
    expect((calls('env_save')[0] as { environment: Environment }).environment.variables).toContainEqual({
      key: 'label',
      value: 'secret-ish text',
    });
  });

  it('an invalid name cannot be added', async () => {
    const ctx = await world();
    const { getByTestId } = card(ctx, { selection: 'x' });
    await fireEvent.input(getByTestId('var-card-name'), { target: { value: '1 bad' } });
    expect((getByTestId('var-card-add') as HTMLButtonElement).disabled).toBe(true);
  });
});

describe('variable card in the body editor', () => {
  function editor(doc: string, ctx: VariableContext): EditorView {
    const parent = document.createElement('div');
    document.body.append(parent);
    return new EditorView({ state: EditorState.create({ doc, extensions: variableExtensions(ctx) }), parent });
  }

  it('hovering a token shows its card', async () => {
    const ctx = await world({ vars: [info('host', 'environment', 'api.dev')] });
    const doc = '{"h":"{{host}}"}';
    const view = editor(doc, ctx);
    // jsdom has no layout: the pointer is placed on the token by position.
    const pos = doc.indexOf('host');
    view.posAtCoords = (() => pos) as typeof view.posAtCoords;
    view.coordsAtPos = (() => ({ left: 0, right: 0, top: 0, bottom: 0 })) as typeof view.coordsAtPos;
    const mark = view.contentDOM.querySelector('.cm-template-defined')!;
    expect(mark.getAttribute('title')).toBeNull();
    mark.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX: 0, clientY: 0 }));
    const shown = await waitFor(() => {
      const el = view.dom.querySelector<HTMLElement>('.cm-tooltip [data-testid="var-card"]');
      expect(el).not.toBeNull();
      return el!;
    });
    expect((shown.querySelector('[data-testid="var-card-value-input"]') as HTMLInputElement).value).toBe('api.dev');
    expect(shown.querySelector('[data-testid="var-card-source"]')?.textContent).toContain('dev');
    view.destroy();
  });

  /** Editor on `doc` with the `{{host}}` mark; `card()` is the open card, if any. */
  async function hostEditor() {
    const ctx = await world({ vars: [info('host', 'environment', 'api.dev')] });
    const view = editor('{"h":"{{host}}"}', ctx);
    const mark = view.contentDOM.querySelector('.cm-template-defined')!;
    const card = () => view.dom.querySelector<HTMLElement>('.cm-tooltip [data-testid="var-card"]');
    const opened = () =>
      waitFor(() => {
        expect(card()).not.toBeNull();
        return card()!;
      });
    const leave = async (el: Element) => {
      el.dispatchEvent(new MouseEvent('mouseleave'));
      await new Promise((r) => setTimeout(r, 350));
    };
    return { view, mark, card, opened, leave };
  }

  it('a hover card stays open while focus is in it, even after the pointer leaves; Escape closes it', async () => {
    const { view, mark, card, opened, leave } = await hostEditor();
    mark.dispatchEvent(new MouseEvent('mousemove', { bubbles: true }));
    const shown = await opened();
    const field = shown.querySelector<HTMLInputElement>('[data-testid="var-card-value-input"]')!;
    field.focus();
    await fireEvent.input(field, { target: { value: 'api.prod' } });
    await leave(view.contentDOM);
    await leave(shown.parentElement!);
    expect(card()).toBe(shown);
    expect(field.value).toBe('api.prod');
    await fireEvent.keyDown(field, { key: 'Escape' });
    await fireEvent.keyDown(field, { key: 'Escape' });
    await waitFor(() => expect(card()).toBeNull());
    view.destroy();
  });

  it('a hover card the pointer left closes', async () => {
    const { view, mark, card, opened, leave } = await hostEditor();
    mark.dispatchEvent(new MouseEvent('mousemove', { bubbles: true }));
    await opened();
    await leave(view.contentDOM);
    expect(card()).toBeNull();
    view.destroy();
  });

  it('clicking a token pins its card until a press outside', async () => {
    const { view, mark, card, opened, leave } = await hostEditor();
    await fireEvent.click(mark);
    await opened();
    await leave(view.contentDOM);
    expect(card()).not.toBeNull();
    await fireEvent.mouseDown(mark);
    expect(card(), 'a press on its own token keeps it').not.toBeNull();
    await fireEvent.mouseDown(document.body);
    await waitFor(() => expect(card()).toBeNull());
    view.destroy();
  });

  it('Save closes the card', async () => {
    const { view, mark, card, opened } = await hostEditor();
    await fireEvent.click(mark);
    const field = (await opened()).querySelector<HTMLInputElement>('[data-testid="var-card-value-input"]')!;
    await fireEvent.input(field, { target: { value: 'api.prod' } });
    await fireEvent.keyDown(field, { key: 'Enter' });
    await waitFor(() => expect(calls('env_save')).toHaveLength(1));
    await waitFor(() => expect(card()).toBeNull());
    view.destroy();
  });

  it('right-click on selected text → Add to Environment… → the text becomes {{name}} and is saved', async () => {
    const ctx = await world();
    const shown: MenuEntry[][] = [];
    setMenuBackend(async (items) => void shown.push(items));
    try {
      const doc = '{"user":"alice"}';
      const view = editor(doc, ctx);
      const from = doc.indexOf('alice');
      view.dispatch({ selection: { anchor: from, head: from + 5 } });
      view.contentDOM.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      const add = shown[0]?.find((e) => 'id' in e && e.id === 'var-card-add');
      expect(add && 'action' in add).toBe(true);
      // The system's own edit commands stay next to it: a paste replaces the selection natively.
      expect(shown[0].flatMap((e) => ('predefined' in e ? [e.predefined] : []))).toEqual(['Cut', 'Copy', 'Paste', 'SelectAll']);
      if (add && 'action' in add) await add.action();
      const name = await waitFor(() => {
        const el = view.dom.querySelector<HTMLInputElement>('.cm-tooltip [data-testid="var-card-name"]');
        expect(el).not.toBeNull();
        return el!;
      });
      expect(name.value).toBe('alice');
      await fireEvent.input(name, { target: { value: 'user' } });
      await fireEvent.click(view.dom.querySelector('.cm-tooltip [data-testid="var-card-add"]')!);
      await waitFor(() => expect(view.state.doc.toString()).toBe('{"user":"{{user}}"}'));
      expect((calls('env_save')[0] as { environment: Environment }).environment.variables).toContainEqual({
        key: 'user',
        value: 'alice',
      });
      view.destroy();
    } finally {
      setMenuBackend(null);
    }
  });
});
