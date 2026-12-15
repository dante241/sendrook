import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../test/ipc-mock';
import type { TemplateInfo_Serialize, TemplateList_Serialize } from '../bindings';
import { notify } from './notify';
import {
  followTemplates,
  loadTemplates,
  pickBodySnippet,
  requestTemplates,
  resetTemplates,
  saveTemplate,
  snippetPick,
  snippets,
  TEMPLATES_CHANGED,
} from './templates';

function info(name: string, kind: 'request' | 'snippet'): TemplateInfo_Serialize {
  const ext = kind === 'request' ? 'req' : 'snippet';
  return { path: `templates/${name}.${ext}.yaml`, name, kind, method: null, url: null, request_kind: null, headers: 0, has_body: false, description: null };
}

const list = (...items: TemplateInfo_Serialize[]): TemplateList_Serialize => ({ workspace: 'Shop', items, warnings: [] });

const names = (items: TemplateInfo_Serialize[]) => items.map((t) => t.name);

beforeEach(() => {
  resetTemplates();
  notify.clear();
});
afterEach(() => resetTemplates());

describe('template list', () => {
  it('splits the list into request templates and snippets', async () => {
    mockCommands({ template_list: () => list(info('Paginated GET', 'request'), info('Tenant headers', 'snippet'), info('Orders', 'request')) });
    await loadTemplates();
    expect(names(get(requestTemplates))).toEqual(['Paginated GET', 'Orders']);
    expect(names(get(snippets))).toEqual(['Tenant headers']);
  });

  it('an answer for the workspace that was left never shows over the new one', async () => {
    let answer!: (l: TemplateList_Serialize) => void;
    mockCommands({ template_list: () => new Promise((resolve) => (answer = resolve)) });
    const slow = loadTemplates();
    resetTemplates();
    answer(list(info('Old', 'request')));
    await slow;
    expect(get(requestTemplates)).toEqual([]);
  });

  it('templates://changed reads the list again', async () => {
    let served = list();
    mockCommands({ template_list: () => served });
    const stop = await followTemplates();
    served = list(info('New one', 'request'));
    await emitEvent(TEMPLATES_CHANGED, { paths: ['templates/New one.req.yaml'] });
    await expect.poll(() => names(get(requestTemplates))).toEqual(['New one']);
    stop();
    expect(calls('template_list')).toHaveLength(1);
  });
});

describe('saving', () => {
  it('a taken name comes back as the error so it can be replaced; nothing is reported yet', async () => {
    mockCommands({
      template_save_request: () => {
        throw { code: 'request_template.exists', message: 'exists', detail: { name: 'List' } };
      },
    });
    const error = await saveTemplate({ kind: 'request', requestId: 'r1', name: 'List' }, 'List', false);
    expect(error?.code).toBe('request_template.exists');
    expect(get(notify.current)).toBeNull();
  });

  it('a body snippet is sent without headers and named as typed', async () => {
    mockCommands({ template_save_snippet: (a) => ({ info: info(a.name, 'snippet'), warnings: [] }) });
    expect(await saveTemplate({ kind: 'snippet', headers: [], body: '{}' }, 'Empty object', true)).toBeNull();
    expect(calls('template_save_snippet')).toEqual([{ name: 'Empty object', snippet: { name: 'Empty object', headers: [], body: '{}' }, replace: true }]);
    expect(get(notify.current)?.key).toBe('editor-snippet-saved');
  });

  it('the first warning is the message, every warning stays listed', async () => {
    const warnings = [
      { code: 'request_template.credential_dropped', args: { location: 'header Authorization' }, message: '' },
      { code: 'request_template.credential_dropped', args: { location: 'auth password' }, message: '' },
    ];
    mockCommands({ template_save_request: (a) => ({ info: info(a.name, 'request'), warnings }) });
    await saveTemplate({ kind: 'request', requestId: 'r1', name: 'List' }, 'List', false);
    const shown = get(notify.current);
    expect(shown?.key).toBe('request_template-credential_dropped');
    expect(shown?.args).toEqual({ location: 'header Authorization' });
    expect(shown?.warnings).toHaveLength(2);
  });
});

describe('choosing a body snippet', () => {
  it('a second pick dismisses the first; the chosen path resolves the second', async () => {
    const first = pickBodySnippet();
    const second = pickBodySnippet();
    expect(await first).toBeNull();
    get(snippetPick)!('templates/json-body.snippet.yaml');
    expect(await second).toBe('templates/json-body.snippet.yaml');
    expect(get(snippetPick)).toBeNull();
  });
});
