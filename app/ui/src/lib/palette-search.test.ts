import { describe, expect, it } from 'vitest';
import type { TemplateInfo, TreeNode } from './bindings';
import {
  flattenRequests,
  paletteMode,
  searchEnvironments,
  searchPalette,
  searchTemplates,
  type PaletteCommand,
  type PaletteItem,
  type PaletteRequest,
} from './palette-search';

let seq = 0;
function req(name: string, url = 'https://x/a', id?: string): PaletteRequest {
  seq += 1;
  return { id: id ?? `r${seq}`, name, url, method: 'GET', path: [] };
}

function requestItems(items: PaletteItem[]): PaletteRequest[] {
  return items.flatMap((i) => (i.kind === 'request' ? [i.request] : []));
}

function node(
  kind: TreeNode['kind'],
  id: string,
  name: string,
  children: TreeNode[] = [],
  extra: { method?: string; url?: string } = {},
): TreeNode {
  return {
    id,
    kind,
    name,
    method: extra.method ?? null,
    url: extra.url ?? null,
    children,
  } as TreeNode;
}

const commands: PaletteCommand[] = [
  { id: 'request.new', label: 'New request', keywords: ['create'] },
  { id: 'tab.close', label: 'Close tab' },
  { id: 'theme.toggle', label: 'Toggle theme' },
];

describe('ac01_b diacritic/case-insensitive match keeps original text', () => {
  it('ac01_b_dang_nhap_ranks_dang_nhap_first_and_keeps_label', () => {
    const target = req('Đăng nhập', 'https://x/auth/session', 'target');
    const requests = [
      req('Đăng nhập lại', 'https://x/auth/relogin'),
      req('Đăng ký', 'https://x/auth/register'),
      req('Danh mục nhập hàng', 'https://x/catalog'),
      target,
    ];
    const { items } = searchPalette('dang nhap', requests, []);
    expect(items.length).toBeGreaterThan(0);
    expect(items[0].kind).toBe('request');
    const first = requestItems(items)[0];
    expect(first.id).toBe('target');
    expect(first.name).toBe('Đăng nhập');
    expect(first.url).toBe('https://x/auth/session');
  });

  it('ac01_b_multi_word_exact_name_ranks_above_a_scattered_one', () => {
    const exact = req('Đăng nhập', 'https://x/a', 'exact');
    const scattered = req('Đăng ký nhập hàng', 'https://x/a', 'scattered');
    const { items } = searchPalette('dang nhap', [scattered, exact], []);
    expect(requestItems(items).map((x) => x.id)).toEqual(['exact', 'scattered']);
    expect(items[0].score).toBeGreaterThan(items[1].score);
  });

  it('ac01_b_upper_case_and_accented_query_matches_plain_name', () => {
    const r = req('login', 'https://x/a', 'plain');
    const { items } = searchPalette('LÓGIN', [r], []);
    expect(requestItems(items).map((x) => x.id)).toEqual(['plain']);
    expect(requestItems(items)[0].name).toBe('login');
  });
});

describe('ac01_c url match, ranking and tie-break', () => {
  it('ac01_c_lgn_matches_request_by_url', () => {
    const r = req('Profile', 'https://x/auth/login', 'by-url');
    const { items, total } = searchPalette('lgn', [r], []);
    expect(requestItems(items).map((x) => x.id)).toEqual(['by-url']);
    expect(total).toBe(1);
    expect(requestItems(items)[0].url).toBe('https://x/auth/login');
  });

  it('ac01_c_exact_beats_prefix_beats_contiguous_beats_scattered', () => {
    const scattered = req('lazy ogre gin', 'https://x/a', 'scattered');
    const contiguous = req('My login', 'https://x/a', 'contiguous');
    const prefix = req('Login page', 'https://x/a', 'prefix');
    const exact = req('Login', 'https://x/a', 'exact');
    const { items } = searchPalette('login', [scattered, contiguous, prefix, exact], []);
    expect(requestItems(items).map((x) => x.id)).toEqual([
      'exact',
      'prefix',
      'contiguous',
      'scattered',
    ]);
    const scores = items.map((i) => i.score);
    for (let k = 1; k < scores.length; k++) expect(scores[k - 1]).toBeGreaterThan(scores[k]);
  });

  it('ac01_c_ties_broken_by_intl_collator_on_name_then_id', () => {
    const requests = [
      req('Z item', 'https://x/a', 'z'),
      req('c item', 'https://x/a', 'c2'),
      req('Đ item', 'https://x/a', 'dd'),
      req('b item', 'https://x/a', 'b'),
      req('c item', 'https://x/a', 'c1'),
    ];
    const { items } = searchPalette('item', requests, []);
    const ids = requestItems(items).map((x) => x.id);
    // Collator order (not code-point order): b < c < Đ < Z; equal names → id.
    expect(ids).toEqual(['b', 'c1', 'c2', 'dd', 'z']);
    const scores = items.map((i) => i.score);
    expect(new Set(scores).size).toBe(1);
  });

  it('ac01_c_no_match_returns_empty_and_zero_total', () => {
    const { items, total } = searchPalette('qqqq', [req('Login'), req('Users')], []);
    expect(items).toEqual([]);
    expect(total).toBe(0);
  });
});

describe('ac01_d flattenRequests includes every request', () => {
  it('ac01_d_null_tree_is_empty', () => {
    expect(flattenRequests(null)).toEqual([]);
  });

  it('ac01_d_requests_inside_nested_folders_are_included', () => {
    const tree = node('Collection', 'col', 'API', [
      node('Request', 'top', 'Health', [], { method: 'GET', url: 'https://x/health' }),
      node('Folder', 'f1', 'Auth', [
        node('Folder', 'f2', 'Deep (collapsed)', [
          node('Request', 'deep', 'Đăng nhập', [], { method: 'POST', url: 'https://x/auth/login' }),
        ]),
        node('Request', 'mid', 'Logout', [], { method: 'DELETE', url: 'https://x/auth/logout' }),
      ]),
      node('Folder', 'empty', 'Empty'),
    ]);
    const flat = flattenRequests(tree);
    expect(flat.map((r) => r.id).sort()).toEqual(['deep', 'mid', 'top']);
    const deep = flat.find((r) => r.id === 'deep')!;
    expect(deep.name).toBe('Đăng nhập');
    expect(deep.method).toBe('POST');
    expect(deep.url).toBe('https://x/auth/login');
    expect(Array.isArray(deep.path)).toBe(true);
  });

  it('ac01_d_request_in_collapsed_folder_is_searchable', () => {
    const tree = node('Collection', 'col', 'API', [
      node('Folder', 'f1', 'Hidden', [
        node('Folder', 'f2', 'Hidden deeper', [
          node('Request', 'hid', 'Đăng nhập', [], { method: 'POST', url: 'https://x/s' }),
        ]),
      ]),
    ]);
    const { items } = searchPalette('dang nhap', flattenRequests(tree), []);
    expect(requestItems(items).map((x) => x.id)).toContain('hid');
  });
});

describe('ac05_c token matching', () => {
  const listUsers = req('List users', 'https://x/api/v1/accounts', 'list-users');
  const others = [req('Create order', 'https://x/orders'), req('Delete item', 'https://x/items')];

  it('ac05_c_usr_lst_finds_list_users', () => {
    const { items } = searchPalette('usr lst', [...others, listUsers], []);
    expect(requestItems(items).map((x) => x.id)).toContain('list-users');
  });

  it('ac05_c_every_token_must_match', () => {
    const { items } = searchPalette('usr zzz', [...others, listUsers], []);
    expect(requestItems(items).map((x) => x.id)).not.toContain('list-users');
  });

  it('ac05_c_tokens_may_match_name_or_url_independently', () => {
    const r = req('List', 'https://x/users', 'split');
    const { items } = searchPalette('usr lst', [r], []);
    expect(requestItems(items).map((x) => x.id)).toEqual(['split']);
  });

  it('ac05_c_extra_whitespace_between_tokens_is_ignored', () => {
    const { items } = searchPalette('  usr\t  lst ', [...others, listUsers], []);
    expect(requestItems(items).map((x) => x.id)).toContain('list-users');
  });

  it('ac05_c_score_is_sum_of_token_scores', () => {
    const scoreOf = (q: string) => {
      const item = searchPalette(q, [listUsers], []).items.find((i) => i.kind === 'request');
      expect(item).toBeDefined();
      return item!.score;
    };
    expect(scoreOf('usr lst')).toBeCloseTo(scoreOf('usr') + scoreOf('lst'));
  });

  it('ac05_c_whitespace_only_query_equals_empty_query', () => {
    const requests = [...others, listUsers];
    expect(searchPalette('   \t ', requests, commands)).toEqual(searchPalette('', requests, commands));
  });
});

describe('contract: commands, limit, total', () => {
  const requests = [req('New thing', 'https://x/new'), req('Close account', 'https://x/close')];

  it('empty_query_lists_the_requests_in_tree_order_then_every_command', () => {
    const { items, total } = searchPalette('', requests, commands);
    expect(requestItems(items).map((r) => r.name)).toEqual(['New thing', 'Close account']);
    expect(items.slice(0, 2).every((i) => i.kind === 'request')).toBe(true);
    expect(items.slice(2).map((i) => (i.kind === 'command' ? i.command.id : '')).sort()).toEqual(
      commands.map((c) => c.id).sort(),
    );
    expect(total).toBe(requests.length + commands.length);
  });

  it('empty_query_caps_the_requests_at_the_limit_but_counts_them_all', () => {
    const many = Array.from({ length: 70 }, (_, k) => req(`Report ${k}`, 'https://x/a', `e${k}`));
    const { items, total } = searchPalette('', many, commands);
    expect(requestItems(items)).toHaveLength(50);
    expect(requestItems(items)[0].id).toBe('e0');
    expect(total).toBe(70 + commands.length);
  });

  it('gt_alone_lists_every_command_and_no_request', () => {
    const { items, total } = searchPalette('>', requests, commands);
    expect(items.every((i) => i.kind === 'command')).toBe(true);
    expect(total).toBe(commands.length);
  });

  it('gt_prefix_searches_commands_only', () => {
    const { items } = searchPalette('>new', requests, commands);
    expect(items.length).toBeGreaterThan(0);
    expect(items.every((i) => i.kind === 'command')).toBe(true);
    const ids = items.map((i) => (i.kind === 'command' ? i.command.id : ''));
    expect(ids).toContain('request.new');
    expect(ids).not.toContain('tab.close');
    const cmd = items.find((i) => i.kind === 'command' && i.command.id === 'request.new');
    expect(cmd?.kind === 'command' && cmd.command.label).toBe('New request');
  });

  it('ac01_e_limit_defaults_to_50_and_total_counts_all_matches', () => {
    const many = Array.from({ length: 120 }, (_, k) => req(`Report ${k}`, 'https://x/a', `m${k}`));
    const { items, total } = searchPalette('report', many, []);
    expect(items).toHaveLength(50);
    expect(total).toBe(120);
  });

  it('explicit_limit_caps_items', () => {
    const many = Array.from({ length: 30 }, (_, k) => req(`Report ${k}`, 'https://x/a', `n${k}`));
    const { items, total } = searchPalette('report', many, [], 10);
    expect(items).toHaveLength(10);
    expect(total).toBe(30);
  });
});

describe('modes and environments', () => {
  it('palette_mode_reads_the_prefix_after_leading_space', () => {
    expect(paletteMode('  >theme')).toEqual({ mode: 'commands', text: 'theme' });
    expect(paletteMode('@prod')).toEqual({ mode: 'env', text: 'prod' });
    expect(paletteMode('users @x')).toEqual({ mode: 'all', text: 'users @x' });
  });

  const envs = [
    { id: null, name: 'No Environment' },
    { id: 'd', name: 'Dev' },
    { id: 'p', name: 'Production' },
    { id: 't', name: 'Môi trường thử' },
  ];

  it('empty_env_text_keeps_every_environment_in_order', () => {
    expect(searchEnvironments('', envs)).toEqual(envs);
  });

  it('env_text_matches_names_accent_and_case_insensitive', () => {
    expect(searchEnvironments('prod', envs).map((e) => e.id)).toEqual(['p']);
    expect(searchEnvironments('MOI TRUONG', envs).map((e) => e.id)).toEqual(['t']);
    expect(searchEnvironments('zzz', envs)).toEqual([]);
  });
});

describe('request templates in the palette', () => {
  const tpl = (name: string, path = `templates/${name}.req.yaml`): TemplateInfo => ({
    path,
    name,
    kind: 'request',
    method: 'GET',
    url: null,
    request_kind: 'http',
    headers: 0,
    has_body: false,
    description: null,
  });
  const templateNames = (items: PaletteItem[]) => items.flatMap((i) => (i.kind === 'template' ? [i.template.name] : []));

  it('a template is found by its name, accents and case aside, beside requests that match too', () => {
    const { items, total } = searchPalette('PAGIN', [req('Paginate users')], [], 50, [tpl('Paginated GET'), tpl('Đăng nhập')]);
    expect(templateNames(items)).toEqual(['Paginated GET']);
    expect(requestItems(items).map((r) => r.name)).toEqual(['Paginate users']);
    expect(total).toBe(2);
    expect(templateNames(searchPalette('dang nhap', [], [], 50, [tpl('Paginated GET'), tpl('Đăng nhập')]).items)).toEqual(['Đăng nhập']);
  });

  it('templates are not listed before anything is typed, nor among commands only', () => {
    const templates = [tpl('Paginated GET')];
    expect(templateNames(searchPalette('', [req('A')], [], 50, templates).items)).toEqual([]);
    expect(templateNames(searchPalette('>pagin', [], [], 50, templates).items)).toEqual([]);
  });

  it('two templates with the same name keep a stable order by path', () => {
    const items = searchPalette('get', [], [], 50, [tpl('Get', 'templates/b.req.yaml'), tpl('Get', 'templates/a.req.yaml')]).items;
    expect(items.flatMap((i) => (i.kind === 'template' ? [i.template.path] : []))).toEqual(['templates/a.req.yaml', 'templates/b.req.yaml']);
  });

  it('searchTemplates keeps the given order and every template on an empty query', () => {
    const list = [tpl('Tenant headers'), tpl('JSON body')];
    expect(searchTemplates('  ', list).map((t) => t.name)).toEqual(['Tenant headers', 'JSON body']);
    expect(searchTemplates('json', list).map((t) => t.name)).toEqual(['JSON body']);
    expect(searchTemplates('zzz', list)).toEqual([]);
  });
});
