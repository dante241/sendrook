import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands, setWindowLabel } from '../../../test/ipc-mock';
import type { TemplateContent, ThemeInfo, TemplateInfo } from '../../bindings';
import { setLang } from '../../i18n';
import { loadExtensions, resetExtensions } from '../../stores/extensions';
import ExtSidebar from './ExtSidebar.svelte';
import TemplateDetail from './TemplateDetail.svelte';
import ThemeGallery from './ThemeGallery.svelte';
import ThemePreviewSheet from './ThemePreviewSheet.svelte';

// The Extensions components: the sidebar dot (Default's fixed half and half, a theme's window colour,
// none for a theme without colours), the gallery's arrow keys using the next theme with wrap-around,
// the preview sheet offering Replace only over an installed theme, and the template preview showing a
// request body, no Body card for a snippet without one, and the latest template after a quick switch.

const theme = (id: string, name: string, main: string | null): ThemeInfo => ({
  id,
  name,
  author: null,
  source: { type: 'builtin' },
  light: true,
  dark: true,
  swatch: { side: null, main },
});
const DEFAULT = theme('builtin:sendrook-default', 'Sendrook Default', '#ffffff');
const NORD = theme('builtin:nord', 'Nord', '#2e3440');
const PLAIN = theme('file:plain', 'Plain', null);

const tpl = (path: string, name: string, kind: TemplateInfo['kind']): TemplateInfo => ({
  path,
  name,
  kind,
  method: kind === 'request' ? 'POST' : null,
  url: kind === 'request' ? '{{baseUrl}}/orders' : null,
  request_kind: kind === 'request' ? 'http' : null,
  headers: 0,
  has_body: false,
  description: null,
});
const ORDER = tpl('templates/order.req.yaml', 'Order', 'request');
const TENANT = tpl('templates/tenant.snippet.yaml', 'Tenant', 'snippet');

const byId = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const allById = (id: string) => Array.from(document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

beforeEach(() => {
  setLang('en');
  setWindowLabel('extensions');
  resetExtensions();
});

afterEach(() => {
  cleanup();
  resetExtensions();
});

describe('ExtSidebar', () => {
  it('draws Default half light half dark, a theme in its window colour and the token for none', async () => {
    mockCommands({
      theme_list: () => ({ themes: [DEFAULT, NORD, PLAIN], active: { info: DEFAULT, def: { schema: 's', name: 'x' }, forced: null }, warnings: [] }),
      template_list: () => ({ workspace: 'Shop', items: [ORDER, TENANT], warnings: [] }),
    });
    render(ExtSidebar);
    await loadExtensions(null);
    const dot = (item: string) =>
      allById('ext-row')
        .find((r) => r.dataset.item === item)!
        .querySelector<HTMLElement>('.dot')!
        .style.getPropertyValue('--theme-dot');
    await waitFor(() => expect(allById('ext-row')).toHaveLength(5));
    expect(dot('theme:builtin:sendrook-default')).toContain('linear-gradient');
    expect(dot('theme:builtin:nord')).toBe('#2e3440');
    expect(dot('theme:file:plain')).toBe('');
    expect(allById('ext-badge').map(text)).toEqual(['request', 'snippet']);
  });
});

describe('ThemeGallery', () => {
  it('arrow keys use the next theme and wrap around', async () => {
    const onuse = vi.fn();
    render(ThemeGallery, { themes: [DEFAULT, NORD, PLAIN], active: PLAIN.id, onuse, onimport: () => {} });
    const swatch = (id: string) => allById('ext-swatch').find((s) => s.dataset.id === id)!;
    expect(swatch(PLAIN.id).tabIndex).toBe(0);
    expect(swatch(NORD.id).tabIndex).toBe(-1);
    await fireEvent.keyDown(swatch(PLAIN.id), { key: 'ArrowRight' });
    await fireEvent.keyDown(swatch(PLAIN.id), { key: 'ArrowUp' });
    expect(onuse.mock.calls).toEqual([[DEFAULT.id], [NORD.id]]);
  });
});

describe('ThemePreviewSheet', () => {
  const pending = (replaces: string | null) => ({
    path: '/in/nord.sendrook-theme.json',
    preview: { info: NORD, def: { schema: 's', name: 'Nord' }, warnings: [], replaces },
  });

  it('offers Replace only when the file replaces an installed theme', () => {
    render(ThemePreviewSheet, { pending: pending(null) });
    expect(byId('ext-preview-replace')).toBeNull();
    expect(byId('ext-preview-install')).not.toBeNull();
    cleanup();
    render(ThemePreviewSheet, { pending: pending('builtin:nord') });
    expect(byId('ext-preview-replace')).not.toBeNull();
  });
});

describe('TemplateDetail', () => {
  const ORDER_CONTENT: TemplateContent = {
    kind: 'request',
    request: { id: '01HX0000000000000000000000', name: 'Order', method: 'POST', url: '{{baseUrl}}/orders', body: { type: 'raw', lang: 'json', text: '{"qty": 1}' } },
  };
  const TENANT_CONTENT: TemplateContent = { kind: 'snippet', snippet: { name: 'Tenant', description: 'Tenant call', headers: [{ key: 'X-Tenant', value: 't' }], body: null } };

  it('shows a request body and no Body card for a snippet without one', async () => {
    mockCommands({ template_read: ({ path }) => (path === ORDER.path ? ORDER_CONTENT : TENANT_CONTENT) });
    const view = render(TemplateDetail, { info: ORDER, workspace: 'Shop' });
    const preview = () => byId('ext-template-preview')!;
    await waitFor(() => expect(text(preview())).toContain('{"qty": 1}'));
    expect(text(preview())).toContain('{{baseUrl}}/orders');
    await view.rerender({ info: TENANT, workspace: 'Shop' });
    await waitFor(() => expect(text(preview())).toContain('X-Tenant'));
    expect(text(preview())).toContain('Tenant call');
    expect(text(preview())).not.toContain('Body');
  });

  it('keeps the template shown when an earlier read answers last', async () => {
    let answerOrder: (c: TemplateContent) => void = () => {};
    mockCommands({
      template_read: ({ path }) => (path === ORDER.path ? new Promise((r) => (answerOrder = r)) : TENANT_CONTENT),
    });
    const view = render(TemplateDetail, { info: ORDER, workspace: 'Shop' });
    await waitFor(() => expect(calls('template_read')).toHaveLength(1));
    await view.rerender({ info: TENANT, workspace: 'Shop' });
    await waitFor(() => expect(text(byId('ext-template-preview'))).toContain('X-Tenant'));
    answerOrder(ORDER_CONTENT);
    await new Promise((r) => setTimeout(r, 10));
    expect(text(byId('ext-template-preview'))).not.toContain('{"qty": 1}');
  });
});
