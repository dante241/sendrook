// The `lib/ui` kit rendered on its own: classes of the design pack, native controls underneath,
// keyboard behaviour of Segmented/SectionTabs, focus handling of Sheet/Alert (AC-06.a–g), the
// Lucide `Icon` (AC-05.b), and the Design System pages in fixture mode (AC-06.h).
//
// | Clause  | Tests |
// | AC-05.b | ac05_b_icon_stroke_by_size_and_hidden_without_label |
// | AC-06.a | ac06_a_button_variants_and_sizes |
// | AC-06.b | ac06_b_popup_wraps_a_native_select |
// | AC-06.c | ac06_c_text_field, ac06_c_search_field, ac06_c_check_and_switch |
// | AC-06.d | ac06_d_segmented_roving_selection |
// | AC-06.e | ac06_e_section_tabs |
// | AC-06.f | ac06_f_sheet_focus_trap_escape_and_return, ac06_f_alert_focus_trap_escape_and_return |
// | AC-06.g | ac06_g_table_card_formrow_menu_empty_toolbar_badges |
// | AC-06.h | ac06_h_design_system_pages_show_every_component |

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { bootEntry, fixtureReady, load, resetPage } from './helpers';

type Json = any;

async function kit(name: string): Promise<Json> {
  return (await load<{ default: Json }>(`lib/ui/${name}.svelte`)).default;
}

const html = (markup: string) => createRawSnippet(() => ({ render: () => markup }));

function mount(component: Json, props: Json = {}) {
  return render(component, { props });
}

afterEach(() => cleanup());

describe('icon', () => {
  it('ac05_b_icon_stroke_by_size_and_hidden_without_label', async () => {
    const Icon = await kit('Icon');
    const a = mount(Icon, { name: 'pin', size: 14 });
    const svg = a.container.querySelector('svg')!;
    expect(svg).not.toBeNull();
    expect(svg.getAttribute('class') ?? '').toContain('lucide-pin');
    expect(svg.getAttribute('stroke-width')).toBe('1.75');
    expect(svg.getAttribute('aria-hidden')).toBe('true');
    const b = mount(Icon, { name: 'pin', size: 12 });
    expect(b.container.querySelector('svg')!.getAttribute('stroke-width')).toBe('2.3');
    const c = mount(Icon, { name: 'pin', label: 'Pinned' });
    const labelled = c.container.querySelector('[aria-label="Pinned"]');
    expect(labelled?.getAttribute('role')).toBe('img');
  });
});

describe('controls', () => {
  it('ac06_a_button_variants_and_sizes', async () => {
    const Button = await kit('Button');
    const click = vi.fn();
    const plain = mount(Button, { onclick: click, children: html('<span>Go</span>') }).container.querySelector('button')!;
    expect(plain.classList.contains('btn')).toBe(true);
    expect(plain.getAttribute('type')).toBe('button');
    await fireEvent.click(plain);
    expect(click).toHaveBeenCalledTimes(1);
    const cls = (props: Json) => mount(Button, { children: html('<span>x</span>'), ...props }).container.querySelector('button')!.classList;
    expect(cls({ variant: 'default' }).contains('def')).toBe(true);
    for (const v of ['danger', 'plain', 'link', 'icon']) expect(cls({ variant: v }).contains(v), v).toBe(true);
    expect(cls({ size: 'sm' }).contains('sm')).toBe(true);
    expect(cls({ size: 'lg' }).contains('lg')).toBe(true);
  });

  it('ac06_b_popup_wraps_a_native_select', async () => {
    const PopUp = await kit('PopUp');
    const change = vi.fn();
    const options = [
      { value: 'a', label: 'Alpha' },
      { value: 'b', label: 'Beta' },
    ];
    const { container } = mount(PopUp, { value: 'a', options, onchange: change, testid: 'pp' });
    const pop = container.querySelector('.pop')!;
    const select = pop.querySelector('select')!;
    expect(select).not.toBeNull();
    expect(Array.from(select.options).map((o) => [o.value, o.textContent?.trim()])).toEqual([
      ['a', 'Alpha'],
      ['b', 'Beta'],
    ]);
    expect(select.value).toBe('a');
    select.value = 'b';
    await fireEvent.change(select);
    expect(change).toHaveBeenCalled();
    const flags = mount(PopUp, { value: 'a', options, plain: true, size: 'sm', disabled: true }).container.querySelector('.pop')!;
    expect(flags.classList.contains('plain')).toBe(true);
    expect(flags.classList.contains('sm')).toBe(true);
    expect(flags.querySelector('select[disabled]')).not.toBeNull();
    expect(mount(PopUp, { value: 'a', options, size: 'lg' }).container.querySelector('.pop.lg')).not.toBeNull();
  });

  it('ac06_c_text_field', async () => {
    const TextField = await kit('TextField');
    const ok = mount(TextField, { value: 'abc' }).container;
    expect(ok.querySelector<HTMLInputElement>('.input')?.value ?? ok.querySelector<HTMLInputElement>('.input input')?.value).toBe('abc');
    const bad = mount(TextField, { value: '', invalid: true, help: 'Required' }).container;
    expect(bad.querySelector('[aria-invalid="true"]')).not.toBeNull();
    expect(bad.querySelector('.err')).not.toBeNull();
    expect(bad.querySelector('.help')?.textContent).toContain('Required');
  });

  it('ac06_c_search_field', async () => {
    const SearchField = await kit('SearchField');
    const empty = mount(SearchField, { value: '', placeholderKey: 'sidebar-filter-placeholder' }).container;
    expect(empty.querySelector('.search')).not.toBeNull();
    expect(empty.querySelector('.clear')).toBeNull();
    expect(empty.querySelector('.cnt')).toBeNull();
    const clear = vi.fn();
    const full = mount(SearchField, { value: 'user', count: 3, placeholderKey: 'sidebar-filter-placeholder', onclear: clear }).container;
    expect(full.querySelector('.cnt')?.textContent?.trim()).toBe('3');
    expect(full.querySelector('.clear')).not.toBeNull();
    const input = full.querySelector('input')!;
    input.focus();
    await fireEvent.keyDown(input, { key: 'Escape' });
    await waitFor(() => expect(input.value).toBe(''));
  });

  it('ac06_c_check_and_switch', async () => {
    const Check = await kit('Check');
    const mixed = mount(Check, { checked: false, mixed: true }).container.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    expect(mixed.classList.contains('check')).toBe(true);
    expect(mixed.indeterminate).toBe(true);
    const Switch = await kit('Switch');
    const sw = mount(Switch, { checked: true, label: 'Follow redirects' }).container.querySelector<HTMLInputElement>('input.switch')!;
    expect(sw.getAttribute('role')).toBe('switch');
    expect(sw.checked).toBe(true);
  });

  it('ac06_d_segmented_roving_selection', async () => {
    const Segmented = await kit('Segmented');
    const options = [
      { value: 'a', labelKey: 'console-filter-all' },
      { value: 'b', labelKey: 'console-filter-requests' },
      { value: 'c', labelKey: 'console-filter-errors' },
    ];
    const { container } = mount(Segmented, { options, value: 'a', testid: 'sg' });
    const seg = container.querySelector('.seg')!;
    const pressed = () => Array.from(seg.querySelectorAll('button')).filter((b) => b.getAttribute('aria-pressed') === 'true');
    expect(pressed()).toHaveLength(1);
    const buttons = seg.querySelectorAll('button');
    buttons[0].focus();
    await fireEvent.keyDown(buttons[0], { key: 'ArrowRight' });
    await waitFor(() => expect(pressed()).toEqual([buttons[1]]));
    expect(document.activeElement).toBe(buttons[1]);
    await fireEvent.keyDown(buttons[1], { key: 'ArrowLeft' });
    await waitFor(() => expect(pressed()).toEqual([buttons[0]]));
    expect(mount(Segmented, { options, value: 'a', variant: 'nav' }).container.querySelector('.seg.nav')).not.toBeNull();
  });

  it('ac06_e_section_tabs', async () => {
    const SectionTabs = await kit('SectionTabs');
    const tabs = [
      { key: 'params', labelKey: 'request-tab-params', count: 0, testid: 'st-params' },
      { key: 'headers', labelKey: 'request-tab-headers', count: 2, testid: 'st-headers' },
      { key: 'body', labelKey: 'request-tab-body', testid: 'st-body' },
    ];
    const { container } = mount(SectionTabs, { tabs, active: 'params', testid: 'st', trailing: html('<i data-testid="st-trailing">t</i>') });
    expect(container.querySelector('.bar.tabsbar')).not.toBeNull();
    const list = container.querySelector('.utabs[role="tablist"]')!;
    expect(list).not.toBeNull();
    expect(container.querySelector('[data-testid="st-trailing"]')).not.toBeNull();
    const tab = (id: string) => container.querySelector<HTMLElement>(`[data-testid="${id}"]`)!;
    expect(tab('st-params').textContent).not.toMatch(/\d/);
    expect(tab('st-headers').textContent).toContain('2');
    const selected = () => Array.from(list.querySelectorAll('[role="tab"]')).filter((t) => t.getAttribute('aria-selected') === 'true');
    expect(selected()).toEqual([tab('st-params')]);
    tab('st-params').focus();
    await fireEvent.keyDown(tab('st-params'), { key: 'ArrowRight' });
    await waitFor(() => expect(selected()).toEqual([tab('st-headers')]));
    await fireEvent.keyDown(tab('st-headers'), { key: 'End' });
    await waitFor(() => expect(selected()).toEqual([tab('st-body')]));
    await fireEvent.keyDown(tab('st-body'), { key: 'Home' });
    await waitFor(() => expect(selected()).toEqual([tab('st-params')]));
  });
});

describe('sheets and alerts', () => {
  async function focusContract(component: Json, props: Json, role: 'dialog' | 'alertdialog') {
    const opener = document.createElement('button');
    opener.textContent = 'open';
    document.body.append(opener);
    opener.focus();
    const close = vi.fn();
    const view = render(component, { props: { ...props, onclose: close } });
    const box = await waitFor(() => {
      const el = document.querySelector<HTMLElement>(`[role="${role}"]`);
      if (!el) throw new Error(`${role} not shown`);
      return el;
    });
    const focusables = () => Array.from(box.querySelectorAll<HTMLElement>('button, input, select, textarea, [tabindex]:not([tabindex="-1"])'));
    await waitFor(() => expect(focusables()[0]).toBe(document.activeElement));
    const last = focusables()[focusables().length - 1];
    last.focus();
    await fireEvent.keyDown(last, { key: 'Tab' });
    expect(box.contains(document.activeElement), 'Tab stays inside').toBe(true);
    expect(document.activeElement).not.toBe(last);
    await fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(close).toHaveBeenCalledTimes(1);
    view.unmount();
    await waitFor(() => expect(document.activeElement).toBe(opener));
    opener.remove();
    return box;
  }

  it('ac06_f_sheet_focus_trap_escape_and_return', async () => {
    const Sheet = await kit('Sheet');
    const box = await focusContract(
      Sheet,
      {
        title: 'Sheet',
        testid: 'kit-sheet',
        children: html('<div><input data-testid="first" /><input data-testid="second" /></div>'),
        footer: html('<div><button class="btn">Cancel</button><button class="btn def">OK</button></div>'),
      },
      'dialog',
    );
    expect(box.classList.contains('sheet')).toBe(true);
    expect(box.getAttribute('aria-modal')).toBe('true');
    expect(box.closest('.dim-win')).not.toBeNull();
  });

  it('ac06_f_alert_focus_trap_escape_and_return', async () => {
    const Alert = await kit('Alert');
    const run = vi.fn();
    const box = await focusContract(
      Alert,
      {
        titleKey: 'confirm-close-title',
        testid: 'kit-alert',
        actions: [
          { labelKey: 'confirm-cancel', variant: 'normal', testid: 'kit-cancel', run },
          { labelKey: 'confirm-save', variant: 'default', testid: 'kit-ok', run },
        ],
      },
      'alertdialog',
    );
    expect(box.classList.contains('alert')).toBe(true);
  });
});

describe('display components', () => {
  it('ac06_g_table_card_formrow_menu_empty_toolbar_badges', async () => {
    const child = html('<span>c</span>');
    const q = async (name: string, props: Json, sel: string) => {
      const C = await kit(name);
      const { container } = mount(C, { children: child, ...props });
      expect(container.querySelector(sel), `${name} → ${sel}`).not.toBeNull();
      return container;
    };
    await q('Table', {}, 'table.tbl[data-table]');
    await q('Card', {}, '.box');
    await q('FormRow', { label: 'Timeout' }, '.frow .l');
    const pick = vi.fn();
    const menu = await q(
      'Menu',
      {
        items: [
          { value: 'a', id: 'a', label: 'Alpha' },
          { value: 'b', id: 'b', label: 'Beta' },
        ],
        onpick: pick,
        testid: 'kit-menu',
      },
      '.menu[role="listbox"]',
    );
    expect(menu.querySelectorAll('.mi[role="option"]')).toHaveLength(2);
    await q('Empty', {}, '.empty');
    await q('Empty', { side: true }, '.side-empty');
    const err = await q('Empty', { tone: 'error' }, '.empty, .side-empty');
    expect(err.innerHTML).toMatch(/error/);
    await q('Toolbar', {}, '.tbar');
    await q('MethodBadge', { method: 'GET' }, '.meth.m-get');
    await q('MethodBadge', { method: 'DELETE' }, '.meth.m-del');
    await q('MethodBadge', { method: 'PURGE' }, '.meth.m-other');
    for (const tone of ['ok', 'warn', 'err']) await q('StatusPill', { tone }, `.st.${tone}`);
    await q('Tag', {}, '.tag');
    await q('Kbd', {}, '.kbd');
    await q('IconTile', { name: 'send' }, '.tile');
  });

  it('ac06_h_design_system_pages_show_every_component', async () => {
    const seen = new Set<string>();
    const want = [
      '.btn.def', '.btn.danger', '.btn.plain', '.btn.link', '.btn.icon', '.btn.sm', '.btn.lg', 'button.btn[disabled]',
      '.pop', '.input', '.search', '.check', 'input.switch', '.seg', '.seg.nav', '.utabs', 'table.tbl', '.box', '.frow',
      '.menu', '.empty', '.meth', '.st.ok', '.st.warn', '.st.err', '.tag', '.kbd', '.tile', '.tbar',
    ];
    for (const screen of ['ds-controls', 'ds-components', 'ds-foundations']) {
      for (const theme of ['light', 'dark']) {
        await bootEntry(`?fixture=${screen}&theme=${theme}`);
        await fixtureReady();
        expect(document.querySelector('[data-testid="ds-page"]'), `${screen} ${theme}`).not.toBeNull();
        for (const sel of want) if (document.querySelector(sel)) seen.add(sel);
      }
    }
    resetPage();
    expect(want.filter((s) => !seen.has(s))).toEqual([]);
  }, 60_000);
});
