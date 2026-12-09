// The `lib/ui` containers rendered on their own (section tabs, sheet, alert, table, card, form row,
// menu, empty state, toolbar) and the Design System pages of the dev fixture.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { createRawSnippet, flushSync, mount, unmount, type Component } from 'svelte';
import { afterAll, afterEach, describe, expect, it, vi } from 'vitest';
import { t } from '../i18n';

type Any = any;

const modules = import.meta.glob('./*.svelte') as Record<string, () => Promise<{ default: Component<Any> }>>;

async function ui(name: string): Promise<Component<Any>> {
  const load = modules[`./${name}.svelte`];
  expect(load, `lib/ui/${name}.svelte`).toBeDefined();
  return (await load()).default;
}

const html = (markup: string) => createRawSnippet(() => ({ render: () => markup }));

afterEach(cleanup);

const TABS = [
  { key: 'params', labelKey: 'editor-tab-params', count: 0, testid: 'st-params' },
  { key: 'headers', labelKey: 'editor-tab-headers', count: 2, testid: 'st-headers' },
  { key: 'body', labelKey: 'editor-tab-body', testid: 'st-body' },
];

describe('SectionTabs', () => {
  it('.bar.tabsbar holding .utabs[role=tablist], one translated tab per entry', async () => {
    const SectionTabs = await ui('SectionTabs');
    const { container } = render(SectionTabs, { tabs: TABS, active: 'params', testid: 'st' });
    const bar = container.querySelector('.bar.tabsbar')!;
    expect(bar).not.toBeNull();
    const list = bar.querySelector('.utabs[role="tablist"]')!;
    expect(list).not.toBeNull();
    const tabs = Array.from(list.querySelectorAll<HTMLElement>('[role="tab"]'));
    expect(tabs.map((el) => el.dataset.testid)).toEqual(['st-params', 'st-headers', 'st-body']);
    expect(tabs[0].textContent).toContain(t('editor-tab-params'));
    expect(tabs[1].textContent).toContain(t('editor-tab-headers'));
    expect(tabs[2].textContent).toContain(t('editor-tab-body'));
  });

  it('exactly the active tab is selected', async () => {
    const SectionTabs = await ui('SectionTabs');
    const { container } = render(SectionTabs, { tabs: TABS, active: 'headers', testid: 'st' });
    const selected = Array.from(container.querySelectorAll('[role="tab"]')).filter((el) => el.getAttribute('aria-selected') === 'true');
    expect(selected.map((el) => el.getAttribute('data-testid'))).toEqual(['st-headers']);
  });

  it('the count shows when above zero and is hidden at zero or when absent', async () => {
    const SectionTabs = await ui('SectionTabs');
    const { container } = render(SectionTabs, { tabs: TABS, active: 'params', testid: 'st' });
    const tab = (id: string) => container.querySelector<HTMLElement>(`[data-testid="${id}"]`)!;
    expect(tab('st-headers').textContent).toContain('2');
    expect(tab('st-params').textContent).not.toMatch(/\d/);
    expect(tab('st-body').textContent).not.toMatch(/\d/);
  });

  it('renders the trailing snippet inside the bar', async () => {
    const SectionTabs = await ui('SectionTabs');
    const { container } = render(SectionTabs, {
      tabs: TABS,
      active: 'params',
      testid: 'st',
      trailing: html('<i data-testid="st-trailing">t</i>'),
    });
    expect(container.querySelector('.bar.tabsbar [data-testid="st-trailing"]')).not.toBeNull();
  });

  it('arrows, Home and End move the selection and the focus', async () => {
    const SectionTabs = await ui('SectionTabs');
    const { container } = render(SectionTabs, { tabs: TABS, active: 'params', testid: 'st' });
    const tab = (id: string) => container.querySelector<HTMLElement>(`[data-testid="${id}"]`)!;
    const selected = () =>
      Array.from(container.querySelectorAll<HTMLElement>('[role="tab"]')).filter((el) => el.getAttribute('aria-selected') === 'true');
    tab('st-params').focus();
    await fireEvent.keyDown(tab('st-params'), { key: 'ArrowRight' });
    await waitFor(() => expect(selected()).toEqual([tab('st-headers')]));
    expect(document.activeElement).toBe(tab('st-headers'));
    await fireEvent.keyDown(tab('st-headers'), { key: 'ArrowLeft' });
    await waitFor(() => expect(selected()).toEqual([tab('st-params')]));
    expect(document.activeElement).toBe(tab('st-params'));
    await fireEvent.keyDown(tab('st-params'), { key: 'End' });
    await waitFor(() => expect(selected()).toEqual([tab('st-body')]));
    expect(document.activeElement).toBe(tab('st-body'));
    await fireEvent.keyDown(tab('st-body'), { key: 'Home' });
    await waitFor(() => expect(selected()).toEqual([tab('st-params')]));
    expect(document.activeElement).toBe(tab('st-params'));
  });

  it('active is bindable: the parent sees the tab picked with the keyboard', async () => {
    const SectionTabs = await ui('SectionTabs');
    const box = { current: 'params' };
    const target = document.body.appendChild(document.createElement('div'));
    const app = mount(SectionTabs, {
      target,
      props: {
        tabs: TABS,
        testid: 'st',
        get active() {
          return box.current;
        },
        set active(v: string) {
          box.current = v;
        },
      },
    });
    flushSync();
    try {
      const first = target.querySelector<HTMLElement>('[data-testid="st-params"]')!;
      first.focus();
      await fireEvent.keyDown(first, { key: 'ArrowRight' });
      expect(box.current).toBe('headers');
    } finally {
      unmount(app);
      target.remove();
    }
  });
});

/** Opens `component` from a focused opener and returns the box with `role`, the close spy and the opener. */
async function open(component: Component<Any>, props: Record<string, unknown>, role: 'dialog' | 'alertdialog') {
  const opener = document.body.appendChild(document.createElement('button'));
  opener.textContent = 'open';
  opener.focus();
  const onclose = vi.fn();
  const view = render(component, { ...props, onclose });
  const box = await waitFor(() => {
    const el = document.querySelector<HTMLElement>(`[role="${role}"]`);
    if (!el) throw new Error(`${role} not shown`);
    return el;
  });
  const focusables = () =>
    Array.from(box.querySelectorAll<HTMLElement>('button, input, select, textarea, [tabindex]:not([tabindex="-1"])'));
  return { box, onclose, opener, view, focusables };
}

/** Focus starts on the first control, Tab and Shift+Tab stay inside, Esc closes, focus returns. */
async function focusContract(component: Component<Any>, props: Record<string, unknown>, role: 'dialog' | 'alertdialog') {
  const { box, onclose, opener, view, focusables } = await open(component, props, role);
  try {
    await waitFor(() => expect(document.activeElement).toBe(focusables()[0]));
    expect(opener.closest('[inert]'), 'the page behind is inert while open').not.toBeNull();
    const all = focusables();
    const last = all[all.length - 1];
    last.focus();
    await fireEvent.keyDown(last, { key: 'Tab' });
    expect(box.contains(document.activeElement), 'Tab stays inside').toBe(true);
    expect(document.activeElement).not.toBe(last);
    all[0].focus();
    await fireEvent.keyDown(all[0], { key: 'Tab', shiftKey: true });
    expect(box.contains(document.activeElement), 'Shift+Tab stays inside').toBe(true);
    expect(document.activeElement).not.toBe(all[0]);
    await fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(onclose).toHaveBeenCalledTimes(1);
    view.unmount();
    await waitFor(() => expect(document.activeElement).toBe(opener));
    expect(document.querySelector('[inert]'), 'inert is lifted on close').toBeNull();
  } finally {
    opener.remove();
  }
}

describe('Sheet', () => {
  const props = {
    title: 'New environment',
    testid: 'kit-sheet',
    children: html('<div><input data-testid="first" /><input data-testid="second" /></div>'),
    footer: html('<div><button type="button">Cancel</button><button type="button">OK</button></div>'),
  };

  it('.dim-win holding .sheet[role=dialog][aria-modal=true] with head, body and foot', async () => {
    const Sheet = await ui('Sheet');
    const { box, view, opener } = await open(Sheet, props, 'dialog');
    try {
      expect(box.classList.contains('sheet')).toBe(true);
      expect(box.getAttribute('aria-modal')).toBe('true');
      expect(box.closest('.dim-win')).not.toBeNull();
      expect(box.querySelector('.sheet-head')?.textContent).toContain('New environment');
      expect(box.querySelector('.sheet-body [data-testid="first"]')).not.toBeNull();
      expect(box.querySelector('.sheet-foot')?.textContent).toContain('OK');
    } finally {
      view.unmount();
      opener.remove();
    }
  });

  it('titleKey is translated into the head', async () => {
    const Sheet = await ui('Sheet');
    const { box, view, opener } = await open(Sheet, { ...props, title: undefined, titleKey: 'editor-tab-settings' }, 'dialog');
    try {
      expect(box.querySelector('.sheet-head')?.textContent).toContain(t('editor-tab-settings'));
    } finally {
      view.unmount();
      opener.remove();
    }
  });

  it('focus on the first control, Tab trapped, Esc closes, focus returns to the opener', async () => {
    await focusContract(await ui('Sheet'), props, 'dialog');
  });

  it('Esc reaches only the innermost of two open modals', async () => {
    const Sheet = await ui('Sheet');
    const outer = await open(Sheet, props, 'dialog');
    const innerClose = vi.fn();
    const inner = render(Sheet, { ...props, testid: 'kit-inner', onclose: innerClose });
    try {
      await fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
      expect(innerClose).toHaveBeenCalledTimes(1);
      expect(outer.onclose).not.toHaveBeenCalled();
    } finally {
      inner.unmount();
      outer.view.unmount();
      outer.opener.remove();
    }
  });
});

describe('Alert', () => {
  const actions = (run: () => void) => [
    { labelKey: 'editor-tab-params', variant: 'normal', testid: 'kit-cancel', run },
    { labelKey: 'editor-tab-body', variant: 'default', testid: 'kit-ok', run },
  ];

  it('.alert[role=alertdialog] with the translated title, message and one button per action', async () => {
    const Alert = await ui('Alert');
    const run = vi.fn();
    const { box, view, opener } = await open(
      Alert,
      { titleKey: 'editor-tab-headers', message: 'Cannot be undone.', actions: actions(run), testid: 'kit-alert' },
      'alertdialog',
    );
    try {
      expect(box.classList.contains('alert')).toBe(true);
      expect(box.textContent).toContain(t('editor-tab-headers'));
      expect(box.textContent).toContain('Cannot be undone.');
      const ok = box.querySelector<HTMLElement>('[data-testid="kit-ok"]')!;
      expect(ok.textContent).toContain(t('editor-tab-body'));
      expect(ok.matches('button.btn.def')).toBe(true);
      expect(box.querySelector('[data-testid="kit-cancel"]')?.textContent).toContain(t('editor-tab-params'));
      await fireEvent.click(ok);
      expect(run).toHaveBeenCalledTimes(1);
    } finally {
      view.unmount();
      opener.remove();
    }
  });

  it('focus starts on the first action button', async () => {
    const Alert = await ui('Alert');
    const { view, opener } = await open(Alert, { titleKey: 'editor-tab-headers', actions: actions(() => {}), testid: 'kit-alert' }, 'alertdialog');
    try {
      await waitFor(() => expect((document.activeElement as HTMLElement).dataset.testid).toBe('kit-cancel'));
    } finally {
      view.unmount();
      opener.remove();
    }
  });

  it('focus on the first action, Tab trapped, Esc closes, focus returns to the opener', async () => {
    await focusContract(await ui('Alert'), { titleKey: 'editor-tab-headers', actions: actions(() => {}), testid: 'kit-alert' }, 'alertdialog');
  });

  const panel = {
    titleKey: 'editor-tab-headers',
    role: 'dialog',
    testid: 'kit-panel',
    children: html('<div class="kit-body"><p>Read me.</p><button type="button" data-testid="kit-a">A</button><button type="button" data-testid="kit-b">B</button></div>'),
  };

  it('the title is a heading naming the box; the role defaults to alertdialog', async () => {
    const Alert = await ui('Alert');
    const { box, view, opener } = await open(Alert, { titleKey: 'editor-tab-headers', actions: actions(() => {}) }, 'alertdialog');
    try {
      const title = box.querySelector('h2.ttl')!;
      expect(title.textContent).toBe(t('editor-tab-headers'));
      expect(box.getAttribute('aria-labelledby')).toBe(title.id);
    } finally {
      view.unmount();
      opener.remove();
    }
  });

  it('role=dialog with children and no actions: the content after the title, no button row', async () => {
    const Alert = await ui('Alert');
    const { box, view, opener } = await open(Alert, panel, 'dialog');
    try {
      expect(box.classList.contains('alert')).toBe(true);
      expect(box.getAttribute('aria-modal')).toBe('true');
      expect(document.querySelector('[role="alertdialog"]')).toBeNull();
      const body = box.querySelector('.kit-body')!;
      expect(body.textContent).toContain('Read me.');
      expect(box.querySelector('h2.ttl')!.compareDocumentPosition(body) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
      expect(box.querySelector('.acts')).toBeNull();
    } finally {
      view.unmount();
      opener.remove();
    }
  });

  it('with children: focus on their first control, Tab trapped, Esc closes, focus returns to the opener', async () => {
    await focusContract(await ui('Alert'), panel, 'dialog');
  });

  it('onkeydown hears keys pressed inside the box, after Esc is taken by the modal', async () => {
    const Alert = await ui('Alert');
    const onkeydown = vi.fn();
    const { box, onclose, view, opener } = await open(Alert, { ...panel, onkeydown }, 'dialog');
    try {
      await fireEvent.keyDown(box.querySelector('[data-testid="kit-b"]')!, { key: 'Enter', metaKey: true });
      expect(onkeydown).toHaveBeenCalledTimes(1);
      expect(onkeydown.mock.calls[0][0].key).toBe('Enter');
      await fireEvent.keyDown(box, { key: 'Escape' });
      expect(onclose).toHaveBeenCalledTimes(1);
      expect(onkeydown).toHaveBeenCalledTimes(1);
      await fireEvent.keyDown(opener, { key: 'Enter' });
      expect(onkeydown).toHaveBeenCalledTimes(1);
    } finally {
      view.unmount();
      opener.remove();
    }
  });
});

describe('display containers', () => {
  it('Table → table.tbl[data-table] around its rows', async () => {
    const Table = await ui('Table');
    const { container } = render(Table, { children: html('<tbody><tr><td>cell</td></tr></tbody>') });
    const table = container.querySelector('table.tbl[data-table]')!;
    expect(table).not.toBeNull();
    expect(table.textContent).toContain('cell');
  });

  it('Card → .box around its content', async () => {
    const Card = await ui('Card');
    const { container } = render(Card, { children: html('<span>inside</span>') });
    expect(container.querySelector('.box')?.textContent).toContain('inside');
  });

  it('FormRow → .frow with a .l label part and the control inside', async () => {
    const FormRow = await ui('FormRow');
    const { container } = render(FormRow, { label: 'Timeout', labelKey: 'editor-tab-settings', children: html('<input data-testid="ctl" />') });
    const row = container.querySelector('.frow')!;
    expect(row).not.toBeNull();
    expect(row.querySelector('.l')).not.toBeNull();
    expect(row.querySelector('[data-testid="ctl"]')).not.toBeNull();
  });

  it('Menu → .menu[role=listbox] with one .mi[role=option] per item; a click picks that item', async () => {
    const Menu = await ui('Menu');
    const onpick = vi.fn();
    const items = [
      { id: 'kit-a', label: 'Alpha' },
      { id: 'kit-b', label: 'Beta', hint: '⌘B' },
      { id: 'kit-c', label: 'Gamma', disabled: true },
    ];
    const { container } = render(Menu, { items, onpick, active: 1, testid: 'kit-menu' });
    const menu = container.querySelector('.menu[role="listbox"]')!;
    expect(menu).not.toBeNull();
    const options = Array.from(menu.querySelectorAll<HTMLElement>('.mi[role="option"]'));
    expect(options.map((el) => el.id)).toEqual(['kit-a', 'kit-b', 'kit-c']);
    expect(options[1].textContent).toContain('⌘B');
    expect(options.map((el) => el.getAttribute('aria-selected'))).toEqual(['false', 'true', 'false']);
    expect(options[1].classList.contains('on')).toBe(true);
    expect(options[2].getAttribute('aria-disabled')).toBe('true');
    await fireEvent.click(options[1]);
    expect(onpick).toHaveBeenCalledTimes(1);
    expect(onpick).toHaveBeenCalledWith(items[1]);
    await fireEvent.click(options[2]);
    expect(onpick, 'a disabled item is not picked').toHaveBeenCalledTimes(1);
  });

  it('Empty → .empty, .side-empty when side, a distinct error tone, and the action', async () => {
    const Empty = await ui('Empty');
    const children = html('<span>Nothing</span>');
    const normal = render(Empty, { children }).container.querySelector('.empty')!;
    expect(normal?.textContent).toContain('Nothing');
    expect(render(Empty, { side: true, children }).container.querySelector('.side-empty')).not.toBeNull();
    expect(normal.classList.contains('error')).toBe(false);
    expect(render(Empty, { tone: 'error', children }).container.querySelector('.empty.error')).not.toBeNull();
    const withAction = render(Empty, { children, action: html('<button data-testid="retry">Retry</button>') }).container;
    expect(withAction.querySelector('.empty [data-testid="retry"]')).not.toBeNull();
  });

  it('Toolbar → .tbar holding its actions in a .glass-grp; ToolbarButton → .tb', async () => {
    const Toolbar = await ui('Toolbar');
    const { container } = render(Toolbar, { children: html('<button data-testid="act">x</button>') });
    expect(container.querySelector('.tbar .glass-grp [data-testid="act"]')).not.toBeNull();
    const ToolbarButton = await ui('ToolbarButton');
    expect(render(ToolbarButton, {}).container.querySelector('button.tb')).not.toBeNull();
  });
});

describe('Design System pages', () => {
  const entry = import.meta.glob('../../main.ts');
  const before = window.location.href;

  afterAll(() => {
    window.history.replaceState(null, '', before);
    cleanup();
    document.body.innerHTML = '';
  });

  /** Every component of the kit in each of its variants and states, as the pages must show them. */
  const WANT = [
    // controls
    'button.btn:not(.def):not(.danger):not(.plain):not(.link):not(.icon)',
    'button.btn.def',
    'button.btn.danger',
    'button.btn.plain',
    'button.btn.link',
    'button.btn.icon',
    'button.btn.sm',
    'button.btn.lg',
    'button.btn[disabled]',
    '.pop select',
    '.pop.plain',
    '.pop.sm',
    '.pop.lg',
    '.pop select[disabled]',
    'input.input',
    'input.input.err',
    'input.input.mono',
    'input.input.lg',
    'input.input[disabled]',
    '.check input:checked',
    '.check input:not(:checked)',
    '.check input:indeterminate',
    '.check input[disabled]',
    'input[type="radio"]',
    'input.switch:checked',
    'input.switch:not(:checked)',
    '.seg:not(.nav)',
    '.seg.nav',
    // containers
    '.bar.tabsbar .utabs[role="tablist"]',
    '.tbar .glass-grp .tb',
    'table.tbl[data-table]',
    '.box .frow .l',
    '.menu[role="listbox"] .mi[role="option"]',
    '.menu .mi.on[aria-selected="true"]',
    '.menu .mi[aria-disabled="true"]',
    '.empty:not(.error)',
    '.empty.error',
    '.empty .btn',
    '.side-empty',
    // badges
    '.st.ok',
    '.st.warn',
    '.st.err',
    '.tag.accent',
    '.tag.err',
    '.meth.m-get',
    '.meth.m-other',
  ];

  it.for(['light', 'dark'] as const)('?fixture=ds-controls|ds-components|ds-foundations shows ds-page with every container (%s)', { timeout: 60_000 }, async (theme) => {
    expect(entry['../../main.ts'], 'src/main.ts').toBeDefined();
    const seen = new Set<string>();
    for (const screen of ['ds-controls', 'ds-components', 'ds-foundations']) {
      cleanup();
      document.body.innerHTML = '<div id="app"></div>';
      window.history.replaceState(null, '', `/?fixture=${screen}&theme=${theme}`);
      vi.resetModules();
      await entry['../../main.ts']();
      const page = await waitFor(
        () => {
          const el = document.querySelector('[data-testid="ds-page"]');
          if (!el) throw new Error(`${screen} shows no ds-page`);
          return el;
        },
        { timeout: 10_000 },
      );
      for (const sel of WANT) if (page.querySelector(sel)) seen.add(sel);
      for (const [label, testid, role] of [
        ['ds-open-sheet', 'ds-sheet', 'dialog'],
        ['ds-open-alert', 'ds-alert', 'alertdialog'],
      ] as const) {
        const button = Array.from(page.querySelectorAll<HTMLElement>('button')).find((el) => el.textContent?.includes(t(label)));
        if (!button) continue;
        seen.add(label);
        button.focus();
        await fireEvent.click(button);
        const box = await waitFor(() => {
          const el = document.querySelector<HTMLElement>(`[data-testid="${testid}"][role="${role}"]`);
          if (!el) throw new Error(`${label} shows no ${testid}`);
          return el;
        });
        await waitFor(() => expect(box.contains(document.activeElement)).toBe(true));
        await fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
        await waitFor(() => expect(document.querySelector(`[data-testid="${testid}"]`)).toBeNull());
        await waitFor(() => expect(document.activeElement).toBe(button));
      }
    }
    expect([...WANT, 'ds-open-sheet', 'ds-open-alert'].filter((sel) => !seen.has(sel))).toEqual([]);
  });
});
