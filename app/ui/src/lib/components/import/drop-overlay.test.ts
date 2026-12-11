// The drop overlay shown while files are dragged over the window, and the drop event source.
//
// Clause → test:
//   drop.ts contract   listenDrop hands the backend's events to the handler and returns its unlisten
//   AC-15.a            one path shows the overlay as a status with the title and the file name;
//                      its icon is 40 px and coloured with --accent
//   AC-15.b            three paths caption the count and the first name; hovering sends nothing
//   AC-17.c            the overlay strings exist in en and vi without an em dash

import { cleanup } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLang, t } from '../../i18n';
import { listenDrop, setDropBackend, type DropEvent } from '../../import/drop';
import { emit, installDrop, mountApp, oneId, previews, textOf, uninstallDrop } from '../../import/drop-test-app';

const sources = import.meta.glob('../../../../../../locales/*/import.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const overlaySource =
  Object.values(
    import.meta.glob('./DropOverlay.svelte', { query: '?raw', import: 'default', eager: true }) as Record<string, string>,
  )[0] ?? '';

beforeEach(() => {
  setLang('en');
  installDrop();
});

afterEach(() => {
  cleanup();
  uninstallDrop();
});

describe('drop events', () => {
  it('listenDrop hands the backend events to the handler and returns its unlisten', async () => {
    let backendHandler: ((e: DropEvent) => void) | null = null;
    let unlistened = 0;
    setDropBackend(async (h) => {
      backendHandler = h;
      return () => void unlistened++;
    });
    const seen: DropEvent[] = [];
    const unlisten = await listenDrop((e) => seen.push(e));
    const enter: DropEvent = { type: 'enter', paths: ['/a.json'] };
    backendHandler!(enter);
    backendHandler!({ type: 'leave' });
    expect(seen).toEqual([enter, { type: 'leave' }]);
    unlisten();
    expect(unlistened).toBe(1);
  });
});

describe('drop overlay', () => {
  it('ac15_a one path shows the overlay as a status with the title and the file name', async () => {
    await mountApp();
    await emit({ type: 'enter', paths: ['/Users/ann/team.postman_collection.json'] });
    const overlay = oneId('drop-overlay');
    expect(overlay).not.toBeNull();
    expect(overlay!.getAttribute('role')).toBe('status');
    expect(textOf(oneId('drop-overlay-title'))).toBe('Drop to import');
    expect(textOf(oneId('drop-overlay-title'))).toBe(t('import-drop-title'));
    expect(textOf(oneId('drop-overlay-caption'))).toBe('team.postman_collection.json');
  });

  it('ac15_a the overlay icon is 40 px and coloured with --accent', async () => {
    await mountApp();
    await emit({ type: 'enter', paths: ['/Users/ann/team.postman_collection.json'] });
    const icon = oneId('drop-overlay')?.querySelector('svg') ?? null;
    expect(icon).not.toBeNull();
    // 40 px through the SVG attributes, inline or computed style, or a 40px rule in the component's styles.
    const is40 = (v: string | null | undefined) => (v ?? '').trim().replace(/px$/, '') === '40';
    const computed = getComputedStyle(icon!);
    const sized =
      (is40(icon!.getAttribute('width')) && is40(icon!.getAttribute('height'))) ||
      (is40(icon!.style.width) && is40(icon!.style.height)) ||
      (is40(computed.width) && is40(computed.height)) ||
      /(?:width|height|inline-size|block-size|font-size)\s*:\s*40px/.test(overlaySource);
    expect(sized, 'icon is 40 px').toBe(true);
    // --accent as colour, fill or stroke, anywhere in the component's styles or attributes.
    const accent = /(?:color|fill|stroke)\s*[:=]\s*["'{]?\s*var\(--accent\)/;
    const rendered = ['fill', 'stroke', 'style', 'color'].map((a) => icon!.getAttribute(a) ?? '').join(';');
    expect(accent.test(overlaySource) || /var\(--accent\)/.test(rendered), 'icon uses --accent').toBe(true);
  });

  it('ac15_b three paths caption the count and the first name; hovering sends nothing', async () => {
    await mountApp();
    await emit({ type: 'enter', paths: ['/d/a.json', '/d/b.har', '/d/c'] });
    expect(textOf(oneId('drop-overlay-caption'))).toBe('3 files · a.json, …');
    expect(textOf(oneId('drop-overlay-caption'))).toBe(t('import-drop-caption', { count: 3, name: 'a.json' }));
    await emit({ type: 'over' });
    await emit({ type: 'over' });
    expect(oneId('drop-overlay')).not.toBeNull();
    expect(previews()).toHaveLength(0);
  });
});

describe('overlay strings', () => {
  const file = (lang: string) =>
    Object.entries(sources).find(([path]) => path.endsWith(`/${lang}/import.ftl`))?.[1] ?? '';
  const message = (src: string, key: string) => {
    const at = src.split('\n').findIndex((line) => line.startsWith(`${key} =`));
    if (at < 0) return null;
    const lines = [src.split('\n')[at]];
    for (const line of src.split('\n').slice(at + 1)) {
      if (!/^\s/.test(line)) break;
      lines.push(line);
    }
    return lines.join('\n');
  };

  it.each(['en', 'vi'])('ac17_c %s has the overlay strings without an em dash', (lang) => {
    for (const key of ['import-drop-title', 'import-drop-caption']) {
      const text = message(file(lang), key);
      expect(text, `${lang} ${key}`).not.toBeNull();
      expect(text).not.toContain('—');
    }
  });
});
