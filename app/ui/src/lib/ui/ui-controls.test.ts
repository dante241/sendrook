// The `lib/ui` controls rendered on their own: the design-pack classes, native controls underneath,
// their states and keyboard behaviour.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { createRawSnippet, flushSync, mount, unmount, type Component } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';

type Any = any;

const modules = import.meta.glob('./*.svelte') as Record<string, () => Promise<{ default: Component<Any> }>>;

async function ui(name: string): Promise<Component<Any>> {
  const load = modules[`./${name}.svelte`];
  expect(load, `lib/ui/${name}.svelte`).toBeDefined();
  return (await load()).default;
}

const html = (markup: string) => createRawSnippet(() => ({ render: () => markup }));

afterEach(cleanup);

describe('Button', () => {
  it('is a button.btn of type button that reports clicks', async () => {
    const Button = await ui('Button');
    const onclick = vi.fn();
    const button = render(Button, { onclick, children: html('<span>Go</span>') }).container.querySelector('button')!;
    expect(button.classList.contains('btn')).toBe(true);
    expect(button.getAttribute('type')).toBe('button');
    expect(button.textContent).toContain('Go');
    await fireEvent.click(button);
    expect(onclick).toHaveBeenCalledTimes(1);
  });

  it.for([
    ['default', 'def'],
    ['danger', 'danger'],
    ['plain', 'plain'],
    ['link', 'link'],
    ['icon', 'icon'],
  ])('variant %s adds .%s', async ([variant, cls]) => {
    const Button = await ui('Button');
    const list = render(Button, { variant, onclick: () => {}, children: html('<span>x</span>') }).container.querySelector('button')!
      .classList;
    expect(list.contains('btn')).toBe(true);
    expect(list.contains(cls)).toBe(true);
    for (const other of ['def', 'danger', 'plain', 'link', 'icon'].filter((c) => c !== cls)) expect(list.contains(other), other).toBe(false);
  });

  it('the normal variant carries no variant class', async () => {
    const Button = await ui('Button');
    const list = render(Button, { variant: 'normal', onclick: () => {}, children: html('<span>x</span>') }).container.querySelector(
      'button',
    )!.classList;
    for (const cls of ['def', 'danger', 'plain', 'link', 'icon']) expect(list.contains(cls), cls).toBe(false);
  });

  it.for([
    ['sm', ['sm'], ['lg']],
    ['md', [], ['sm', 'lg']],
    ['lg', ['lg'], ['sm']],
  ] as const)('size %s', async ([size, has, lacks]) => {
    const Button = await ui('Button');
    const list = render(Button, { size, onclick: () => {}, children: html('<span>x</span>') }).container.querySelector('button')!
      .classList;
    for (const cls of has) expect(list.contains(cls), cls).toBe(true);
    for (const cls of lacks) expect(list.contains(cls), cls).toBe(false);
  });
});

describe('PopUp', () => {
  const options = [
    { value: 'a', label: 'Alpha' },
    { value: 'b', label: 'Beta' },
  ];

  it('wraps a real <select> in .pop with the options and the current value', async () => {
    const PopUp = await ui('PopUp');
    const onchange = vi.fn();
    const { container } = render(PopUp, { value: 'b', options, onchange });
    const select = container.querySelector('.pop select') as HTMLSelectElement;
    expect(select).not.toBeNull();
    expect([...select.options].map((o) => [o.value, o.textContent?.trim()])).toEqual([
      ['a', 'Alpha'],
      ['b', 'Beta'],
    ]);
    expect(select.value).toBe('b');
    expect(select.disabled).toBe(false);
  });

  it('a choice made in the select is reported and kept', async () => {
    const PopUp = await ui('PopUp');
    const onchange = vi.fn();
    const { container } = render(PopUp, { value: 'a', options, onchange });
    const select = container.querySelector('.pop select') as HTMLSelectElement;
    select.value = 'b';
    await fireEvent.change(select);
    expect(onchange).toHaveBeenCalled();
    expect(select.value).toBe('b');
  });

  it.for([
    [{ plain: true }, ['plain']],
    [{ size: 'sm' }, ['sm']],
    [{ size: 'lg' }, ['lg']],
    [{}, []],
  ] as const)('flags %o add %o', async ([props, classes]) => {
    const PopUp = await ui('PopUp');
    const pop = render(PopUp, { value: 'a', options, onchange: () => {}, ...props }).container.querySelector('.pop')!;
    for (const cls of ['plain', 'sm', 'lg']) expect(pop.classList.contains(cls), cls).toBe((classes as readonly string[]).includes(cls));
  });

  it('disabled disables the select itself', async () => {
    const PopUp = await ui('PopUp');
    const pop = render(PopUp, { value: 'a', options, onchange: () => {}, disabled: true }).container.querySelector('.pop')!;
    expect(pop.querySelector('select[disabled]')).not.toBeNull();
  });

  it('a tag leads the face with its label, outside the select', async () => {
    const PopUp = await ui('PopUp');
    const pop = render(PopUp, { value: 'a', options, onchange: () => {}, tag: { label: 'A', tone: 'accent' } }).container.querySelector('.pop')!;
    const tag = pop.querySelector<HTMLElement>('.tag');
    expect(tag).not.toBeNull();
    expect(tag!.textContent?.trim()).toBe('A');
    expect(tag!.closest('select')).toBeNull();
    // Leading: the tag comes before the shown value.
    const face = [...pop.querySelectorAll<HTMLElement>('*')].find((el) => el !== tag && el.textContent?.trim() === 'Alpha' && !el.closest('select'));
    expect(face).toBeDefined();
    expect(tag!.compareDocumentPosition(face!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it('the tag tone changes its look; without a tag none is drawn', async () => {
    const PopUp = await ui('PopUp');
    const look = (tone: string) => {
      const tag = render(PopUp, { value: 'a', options, onchange: () => {}, tag: { label: 'T', tone } }).container.querySelector<HTMLElement>('.pop .tag')!;
      const out = `${tag.className}|${tag.getAttribute('style') ?? ''}`;
      cleanup();
      return out;
    };
    expect(look('accent')).not.toBe(look('post'));
    const pop = render(PopUp, { value: 'a', options, onchange: () => {} }).container.querySelector('.pop')!;
    expect(pop.querySelector('.tag')).toBeNull();
  });

  it('an icon leads the value and a caption follows it, both outside the select', async () => {
    const PopUp = await ui('PopUp');
    const pop = render(PopUp, { value: 'a', options, onchange: () => {}, icon: 'git-branch', caption: '↑1 ↓2' }).container.querySelector('.pop')!;
    const icon = [...pop.querySelectorAll('svg')].find((s) => !s.closest('.chev'));
    expect(icon).toBeDefined();
    const caption = [...pop.querySelectorAll<HTMLElement>('*')].find((el) => el.textContent?.trim() === '↑1 ↓2' && el.children.length === 0);
    expect(caption).toBeDefined();
    expect(caption!.closest('select')).toBeNull();
    const face = [...pop.querySelectorAll<HTMLElement>('*')].find((el) => el.textContent?.trim() === 'Alpha' && el.children.length === 0 && !el.closest('select'));
    expect(face).toBeDefined();
    expect(icon!.compareDocumentPosition(face!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(face!.compareDocumentPosition(caption!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect((pop.querySelector('select') as HTMLSelectElement).value).toBe('a');
  });

  it('without icon or caption only the value and the chevron are drawn', async () => {
    const PopUp = await ui('PopUp');
    const pop = render(PopUp, { value: 'a', options, onchange: () => {} }).container.querySelector('.pop')!;
    expect(pop.querySelectorAll('svg')).toHaveLength(1);
    expect(pop.textContent?.replace(/\s/g, '')).toBe('AlphaAlphaBeta');
  });
});

describe('MenuPopUp', () => {
  const options = [
    { value: 'get', label: 'GET', group: 'Method' },
    { value: 'post', label: 'POST', group: 'Method' },
    { value: 'kind:http', label: 'HTTP', group: 'Change request type', current: true },
    { value: 'kind:websocket', label: 'WebSocket', face: 'WS', group: 'Change request type' },
    { value: 'kind:sse', label: 'Server-Sent Events', face: 'SSE', group: 'Change request type' },
  ];
  const rows = (list: Element) =>
    [...list.querySelectorAll('[role="option"], .mh')].map((el) =>
      el.classList.contains('mh') ? `# ${el.textContent}` : `${el.getAttribute('aria-current') ? '✓ ' : ''}${el.textContent}`,
    );
  const listOf = (face: HTMLElement) => document.getElementById(face.getAttribute('aria-controls') ?? '');

  it('a click opens the app list under the face: group headers, the value and the current option marked', async () => {
    const MenuPopUp = await ui('MenuPopUp');
    const { container } = render(MenuPopUp, { value: 'get', options, label: 'Method', testid: 'm' });
    const face = container.querySelector('button.pop') as HTMLButtonElement;
    expect(face.textContent?.trim()).toBe('GET');
    expect(face.getAttribute('aria-haspopup')).toBe('listbox');
    expect(container.querySelector('select')).toBeNull();
    await fireEvent.click(face);
    expect(face.getAttribute('aria-expanded')).toBe('true');
    expect(rows(listOf(face)!)).toEqual(['# Method', '✓ GET', 'POST', '# Change request type', '✓ HTTP', 'WebSocket', 'Server-Sent Events']);
  });

  it('one click on an option reports it, closes the list and keeps the focus on the face', async () => {
    const MenuPopUp = await ui('MenuPopUp');
    const onchange = vi.fn();
    const { container } = render(MenuPopUp, { value: 'get', options, label: 'Method', onchange });
    const face = container.querySelector('button.pop') as HTMLButtonElement;
    face.focus();
    await fireEvent.click(face);
    const ws = [...listOf(face)!.querySelectorAll('[role="option"]')].find((o) => o.textContent === 'WebSocket')!;
    await fireEvent.click(ws);
    expect(onchange).toHaveBeenCalledTimes(1);
    expect(onchange).toHaveBeenCalledWith('kind:websocket');
    expect(face.getAttribute('aria-expanded')).toBe('false');
    expect(document.activeElement).toBe(face);
  });

  it('keys: ArrowDown opens on the value, arrows skip headers, Enter picks; Escape closes without a pick', async () => {
    const MenuPopUp = await ui('MenuPopUp');
    const onchange = vi.fn();
    const { container } = render(MenuPopUp, { value: 'post', options, label: 'Method', onchange });
    const face = container.querySelector('button.pop') as HTMLButtonElement;
    const highlighted = () => document.getElementById(face.getAttribute('aria-activedescendant') ?? '')?.textContent;
    await fireEvent.keyDown(face, { key: 'ArrowDown' });
    expect(highlighted()).toBe('POST');
    await fireEvent.keyDown(face, { key: 'ArrowDown' });
    expect(highlighted()).toBe('HTTP');
    await fireEvent.keyDown(face, { key: 's' });
    expect(highlighted()).toBe('Server-Sent Events');
    await fireEvent.keyDown(face, { key: 'Escape' });
    expect(listOf(face)).toBeNull();
    expect(onchange).not.toHaveBeenCalled();
    await fireEvent.keyDown(face, { key: 'Enter' });
    await fireEvent.keyDown(face, { key: 'End' });
    await fireEvent.keyDown(face, { key: 'Enter' });
    expect(onchange).toHaveBeenCalledWith('kind:sse');
    expect(listOf(face)).toBeNull();
  });

  it('the face reads the face text of a value that has one', async () => {
    const MenuPopUp = await ui('MenuPopUp');
    const { container } = render(MenuPopUp, { value: 'kind:websocket', options, label: 'Kind' });
    expect(container.querySelector('button.pop')?.textContent?.trim()).toBe('WS');
  });
});

describe('TextField', () => {
  it('is an .input showing its value, valid by default', async () => {
    const TextField = await ui('TextField');
    const { container } = render(TextField, { value: 'abc' });
    const input = (container.querySelector('input.input') ?? container.querySelector('.input input')) as HTMLInputElement;
    expect(input.value).toBe('abc');
    expect(container.querySelector('[aria-invalid="true"]')).toBeNull();
    expect(container.querySelector('.err')).toBeNull();
  });

  it('invalid marks the field .err and aria-invalid, and shows the help text', async () => {
    const TextField = await ui('TextField');
    const { container } = render(TextField, { value: '', invalid: true, help: 'Required' });
    const input = container.querySelector('input') as HTMLInputElement;
    expect(input.getAttribute('aria-invalid')).toBe('true');
    expect(container.querySelector('.err')).not.toBeNull();
    expect(container.querySelector('.help')?.textContent).toContain('Required');
  });

  it('help text without an error', async () => {
    const TextField = await ui('TextField');
    const { container } = render(TextField, { value: '', help: 'Seconds' });
    expect(container.querySelector('.help')?.textContent).toContain('Seconds');
    expect(container.querySelector('.err')).toBeNull();
  });

  it('multiline is a textarea.input with the value, rows and placeholder; single-line by default', async () => {
    const TextField = await ui('TextField');
    const { container } = render(TextField, { value: 'a\nb', multiline: true, rows: 4, placeholder: 'Message', testid: 'msg' });
    const ta = container.querySelector('textarea.input') as HTMLTextAreaElement;
    expect(ta).not.toBeNull();
    expect(ta.value).toBe('a\nb');
    expect(ta.rows).toBe(4);
    expect(ta.placeholder).toBe('Message');
    expect(ta.dataset.testid).toBe('msg');
    expect(container.querySelector('input')).toBeNull();
    cleanup();
    const single = render(TextField, { value: '' }).container;
    expect(single.querySelector('textarea')).toBeNull();
    expect(single.querySelector('input.input')).not.toBeNull();
  });

  it('multiline keeps the error state and leaves Enter to the textarea', async () => {
    const TextField = await ui('TextField');
    const { container } = render(TextField, { value: '', multiline: true, invalid: true, help: 'Required' });
    const ta = container.querySelector('textarea') as HTMLTextAreaElement;
    expect(ta.getAttribute('aria-invalid')).toBe('true');
    expect(ta.classList.contains('err')).toBe(true);
    expect(ta.getAttribute('aria-describedby')).toBe(container.querySelector('.help')!.id);
    const ev = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true });
    ta.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(false);
  });
});

describe('SearchField', () => {
  it('empty: .search with neither count nor clear', async () => {
    const SearchField = await ui('SearchField');
    const { container } = render(SearchField, { value: '', placeholderKey: 'sidebar-filter-placeholder' });
    expect(container.querySelector('.search input')).not.toBeNull();
    expect(container.querySelector('.cnt')).toBeNull();
    expect(container.querySelector('.clear')).toBeNull();
  });

  it('shows .cnt with the count when given', async () => {
    const SearchField = await ui('SearchField');
    const { container } = render(SearchField, { value: 'user', count: 3, placeholderKey: 'sidebar-filter-placeholder' });
    expect(container.querySelector('.search .cnt')?.textContent?.trim()).toBe('3');
  });

  it('shows .clear once there is text', async () => {
    const SearchField = await ui('SearchField');
    const { container } = render(SearchField, { value: '', placeholderKey: 'sidebar-filter-placeholder' });
    const input = container.querySelector('input') as HTMLInputElement;
    await fireEvent.input(input, { target: { value: 'u' } });
    await waitFor(() => expect(container.querySelector('.search .clear')).not.toBeNull());
  });

  it('Escape clears the text', async () => {
    const SearchField = await ui('SearchField');
    const { container } = render(SearchField, { value: 'user', placeholderKey: 'sidebar-filter-placeholder', onclear: () => {} });
    const input = container.querySelector('input') as HTMLInputElement;
    input.focus();
    await fireEvent.keyDown(input, { key: 'Escape' });
    await waitFor(() => expect(input.value).toBe(''));
    expect(container.querySelector('.clear')).toBeNull();
  });
});

describe('Check and Switch', () => {
  it('Check is a real checkbox with .check, indeterminate when mixed', async () => {
    const Check = await ui('Check');
    const mixed = render(Check, { checked: false, mixed: true }).container.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    expect(mixed.classList.contains('check')).toBe(true);
    expect(mixed.indeterminate).toBe(true);
    const plain = render(Check, { checked: true }).container.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    expect(plain.checked).toBe(true);
    expect(plain.indeterminate).toBe(false);
  });

  it('Switch is input.switch with role switch', async () => {
    const Switch = await ui('Switch');
    const { container } = render(Switch, { checked: true, label: 'Follow redirects' });
    const sw = container.querySelector<HTMLInputElement>('input.switch')!;
    expect(sw.getAttribute('role')).toBe('switch');
    expect(sw.checked).toBe(true);
  });
});

describe('Segmented', () => {
  const options = [
    { value: 'pretty', labelKey: 'viewer-mode-pretty' },
    { value: 'raw', labelKey: 'viewer-mode-raw' },
    { value: 'hex', labelKey: 'viewer-mode-hex' },
  ];

  const buttons = (container: HTMLElement) => [...container.querySelectorAll<HTMLButtonElement>('.seg button')];
  const pressed = (container: HTMLElement) => buttons(container).filter((b) => b.getAttribute('aria-pressed') === 'true');

  it('.seg with one button per option, exactly the current one pressed', async () => {
    const Segmented = await ui('Segmented');
    const { container } = render(Segmented, { options, value: 'raw' });
    expect(buttons(container)).toHaveLength(3);
    expect(pressed(container)).toEqual([buttons(container)[1]]);
    expect(container.querySelector('.seg.nav')).toBeNull();
  });

  it('ArrowRight / ArrowLeft move the selection and the focus', async () => {
    const Segmented = await ui('Segmented');
    const { container } = render(Segmented, { options, value: 'pretty' });
    const [first, second] = buttons(container);
    first.focus();
    await fireEvent.keyDown(first, { key: 'ArrowRight' });
    await waitFor(() => expect(pressed(container)).toEqual([second]));
    expect(document.activeElement).toBe(second);
    await fireEvent.keyDown(second, { key: 'ArrowLeft' });
    await waitFor(() => expect(pressed(container)).toEqual([first]));
    expect(document.activeElement).toBe(first);
  });

  it('variant nav adds .nav', async () => {
    const Segmented = await ui('Segmented');
    expect(render(Segmented, { options, value: 'raw', variant: 'nav' }).container.querySelector('.seg.nav')).not.toBeNull();
  });
});

describe('ToggleChip', () => {
  it('is a button of type button whose aria-pressed follows pressed, and reports clicks', async () => {
    const ToggleChip = await ui('ToggleChip');
    const onclick = vi.fn();
    const off = render(ToggleChip, { pressed: false, onclick, title: 'notify', children: html('<span>notify</span>') }).container
      .querySelector('button')!;
    expect(off.getAttribute('type')).toBe('button');
    expect(off.getAttribute('aria-pressed')).toBe('false');
    expect(off.title).toBe('notify');
    await fireEvent.click(off);
    expect(onclick).toHaveBeenCalledTimes(1);
    const on = render(ToggleChip, { pressed: true, onclick, children: html('<span>x</span>') }).container.querySelector('button')!;
    expect(on.getAttribute('aria-pressed')).toBe('true');
  });
});

describe('badges', () => {
  it.for([
    ['GET', 'm-get'],
    ['POST', 'm-post'],
    ['PUT', 'm-put'],
    ['PATCH', 'm-patch'],
    ['DELETE', 'm-del'],
    ['HEAD', 'm-head'],
    ['OPTIONS', 'm-options'],
    ['PURGE', 'm-other'],
  ])('MethodBadge %s → .meth.%s', async ([method, cls]) => {
    const MethodBadge = await ui('MethodBadge');
    const el = render(MethodBadge, { method }).container.querySelector('.meth')!;
    expect(el.classList.contains(cls)).toBe(true);
    expect([...el.classList].filter((c) => c.startsWith('m-'))).toEqual([cls]);
  });

  it.for(['ok', 'warn', 'err'])('StatusPill tone %s → .st.%s with its content', async (tone) => {
    const StatusPill = await ui('StatusPill');
    const el = render(StatusPill, { tone, children: html('<span>200 OK</span>') }).container.querySelector(`.st.${tone}`)!;
    expect(el).not.toBeNull();
    expect(el.textContent).toContain('200 OK');
  });

  it.for([
    ['Tag', '.tag'],
    ['Kbd', '.kbd'],
  ])('%s → %s with its content', async ([name, sel]) => {
    const C = await ui(name);
    const el = render(C, { children: html('<span>Cmd</span>') }).container.querySelector(sel)!;
    expect(el).not.toBeNull();
    expect(el.textContent).toContain('Cmd');
  });

  it('IconTile → .tile', async () => {
    const IconTile = await ui('IconTile');
    expect(render(IconTile, {}).container.querySelector('.tile')).not.toBeNull();
  });
});

describe('two-way binding', () => {
  const mounted: (() => void)[] = [];
  afterEach(() => mounted.splice(0).forEach((done) => done()));

  /** Mounts `C` with `key` bound to `box.current`, as `bind:key={box.current}` in a parent would. */
  async function bound(name: string, key: string, initial: unknown, rest: Record<string, unknown> = {}) {
    const C = await ui(name);
    const box = { current: initial };
    const target = document.body.appendChild(document.createElement('div'));
    const app = mount(C, {
      target,
      props: {
        ...rest,
        get [key]() {
          return box.current;
        },
        set [key](v: unknown) {
          box.current = v;
        },
      },
    });
    flushSync();
    mounted.push(() => {
      unmount(app);
      target.remove();
    });
    return { target, box };
  }

  it('PopUp value follows the select', async () => {
    const { target, box } = await bound('PopUp', 'value', 'a', {
      options: [
        { value: 'a', label: 'Alpha' },
        { value: 'b', label: 'Beta' },
      ],
      onchange: () => {},
    });
    const select = target.querySelector('select')!;
    select.value = 'b';
    await fireEvent.change(select);
    expect(box.current).toBe('b');
  });

  it('multiline TextField value follows typing, new lines included', async () => {
    const { target, box } = await bound('TextField', 'value', '', { multiline: true });
    const ta = target.querySelector('textarea') as HTMLTextAreaElement;
    ta.value = 'feat: x\n\nbody';
    await fireEvent.input(ta);
    expect(box.current).toBe('feat: x\n\nbody');
  });

  it('TextField value follows typing', async () => {
    const { target, box } = await bound('TextField', 'value', '');
    await fireEvent.input(target.querySelector('input')!, { target: { value: 'typed' } });
    expect(box.current).toBe('typed');
  });

  it('SearchField value follows typing and Escape', async () => {
    const { target, box } = await bound('SearchField', 'value', '', { placeholderKey: 'sidebar-filter-placeholder' });
    const input = target.querySelector('input')!;
    await fireEvent.input(input, { target: { value: 'user' } });
    expect(box.current).toBe('user');
    await fireEvent.keyDown(input, { key: 'Escape' });
    expect(box.current).toBe('');
  });

  it.for([
    ['Check', 'input[type="checkbox"]', false, {}],
    ['Switch', 'input.switch', true, { label: 'Follow redirects' }],
  ] as const)('%s checked follows a click', async ([name, sel, initial, rest]) => {
    const { target, box } = await bound(name, 'checked', initial, rest);
    await fireEvent.click(target.querySelector(sel)!);
    expect(box.current).toBe(!initial);
  });

  it('Segmented value follows the arrow keys', async () => {
    const { target, box } = await bound('Segmented', 'value', 'a', {
      options: [
        { value: 'a', labelKey: 'viewer-mode-pretty' },
        { value: 'b', labelKey: 'viewer-mode-raw' },
      ],
    });
    const first = target.querySelector<HTMLButtonElement>('.seg button')!;
    first.focus();
    await fireEvent.keyDown(first, { key: 'ArrowRight' });
    expect(box.current).toBe('b');
  });
});
