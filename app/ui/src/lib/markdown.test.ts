// Markdown → sanitised HTML (AC-16.a–d) and the lazy-loading rule for the Markdown libraries (AC-16.g).

import { describe, expect, it } from 'vitest';

async function render(md: string): Promise<HTMLElement> {
  const { renderMarkdown } = await import('./markdown');
  const out = await renderMarkdown(md);
  expect(typeof out).toBe('string');
  const t = document.createElement('template');
  t.innerHTML = out;
  const div = document.createElement('div');
  div.appendChild(t.content);
  return div;
}

describe('AC-16.a renders Markdown structure', () => {
  it('ac16_a_headings_lists_tables_code_quotes_emphasis_and_links', async () => {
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
    const out = await render(md);
    expect(out.querySelector('h1')?.textContent).toBe('A');
    expect(out.querySelector('ul > li')?.textContent).toBe('x');
    const table = out.querySelector('table');
    expect(table).not.toBeNull();
    expect(table!.querySelectorAll('th')).toHaveLength(2);
    expect(Array.from(out.querySelectorAll('code')).some((c) => c.textContent === 'code')).toBe(true);
    expect(out.querySelector('pre')?.textContent).toContain('block');
    expect(out.querySelector('blockquote')?.textContent).toContain('q');
    expect(out.querySelector('strong')?.textContent).toBe('b');
    const links = Array.from(out.querySelectorAll('a')).map((a) => [a.textContent, a.getAttribute('href')]);
    expect(links).toEqual([
      ['x', 'https://a.b'],
      ['h', '#h'],
    ]);
  });
});

describe('AC-16.b strips active content and attributes', () => {
  it.each([
    ['script', '<script>alert(1)</script>'],
    ['img', '<img src=x onerror=alert(1)>'],
    ['iframe', '<iframe src="https://e"></iframe>'],
    ['svg', '<svg><circle/></svg>'],
    ['math', '<math><mi>x</mi></math>'],
    ['form', '<form><input></form>'],
    ['style', '<style>p{}</style>'],
  ])('ac16_b_no_%s_element', async (tag, markup) => {
    const out = await render(`before\n\n${markup}\n\nafter`);
    expect(out.querySelector(tag)).toBeNull();
    expect(out.querySelector('input')).toBeNull();
    for (const el of Array.from(out.querySelectorAll('*'))) {
      for (const attr of Array.from(el.attributes)) expect(attr.name.startsWith('on'), `${el.tagName} ${attr.name}`).toBe(false);
    }
  });

  it('ac16_b_no_style_id_name_class_or_event_attributes', async () => {
    const md = [
      '<p style="color:red" id="i" name="n" class="c" onclick="x()">text</p>',
      '',
      '# Heading',
      '',
      '```js',
      'let a = 1;',
      '```',
      '',
      '[l](https://a.b)',
    ].join('\n');
    const out = await render(md);
    for (const el of Array.from(out.querySelectorAll('*'))) {
      for (const attr of Array.from(el.attributes)) {
        const bad = ['style', 'id', 'name', 'class'].includes(attr.name) || attr.name.startsWith('on');
        expect(bad, `${el.tagName} ${attr.name}`).toBe(false);
      }
    }
  });
});

describe('AC-16.c only http/https/# links keep an href', () => {
  it.each([
    'javascript:alert(1)',
    'JaVaScRiPt:x',
    '&#106;avascript:x',
    'data:text/html,x',
    'file:///etc/passwd',
    'tauri://x',
    'ipc://x',
    'vbscript:x',
  ])('ac16_c_link_to_%s_loses_its_href', async (href) => {
    const out = await render(`[click me](${href})`);
    for (const a of Array.from(out.querySelectorAll('a'))) expect(a.hasAttribute('href'), a.outerHTML).toBe(false);
    expect(out.textContent).toContain('click me');
  });

  it('ac16_c_autolinks_and_reference_links_follow_the_same_rule', async () => {
    const out = await render('<javascript:alert(1)>\n\n[r][ref]\n\n[ref]: vbscript:x');
    for (const a of Array.from(out.querySelectorAll('a'))) expect(a.hasAttribute('href'), a.outerHTML).toBe(false);
    expect(out.textContent).toContain('r');
  });
});

describe('AC-16.d raw HTML is text and images are dropped', () => {
  it('ac16_d_raw_html_shows_as_text', async () => {
    const out = await render('<b>x</b> and more');
    expect(out.querySelector('b')).toBeNull();
    expect(out.textContent).toContain('<b>x</b>');
  });

  it('ac16_d_html_block_shows_as_text', async () => {
    const out = await render('<div>\nblock\n</div>');
    expect(out.querySelector('div')).toBeNull();
    expect(out.textContent).toContain('<div>');
  });

  it('ac16_d_images_are_not_rendered', async () => {
    const out = await render('![a](https://t/x.png)');
    expect(out.querySelector('img')).toBeNull();
  });
});

describe('AC-16.g Markdown libraries load lazily from one module', () => {
  const sources = import.meta.glob('/src/**/*.{ts,svelte}', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
  const app = Object.entries(sources).filter(([path]) => !/\.test\.ts$/.test(path));

  it('ac16_g_only_markdown_ts_imports_marked_or_dompurify', () => {
    const users = app
      .filter(([, text]) => /from\s+['"](marked|dompurify)['"]|import\(\s*['"](marked|dompurify)['"]\s*\)/.test(text))
      .map(([path]) => path.replace(/^.*\/src\//, 'src/'));
    expect(users).toEqual(['src/lib/markdown.ts']);
  });

  it('ac16_g_markdown_ts_is_never_imported_statically', () => {
    const staticImport = /^\s*import\s+(?!type\b)[^;]*from\s+['"][^'"]*\/markdown(\.ts)?['"]/m;
    const offenders = app.filter(([, text]) => staticImport.test(text)).map(([path]) => path);
    expect(offenders).toEqual([]);
    expect(app.some(([path]) => /src\/(App\.svelte|main\.ts)$/.test(path))).toBe(true);
  });
});
