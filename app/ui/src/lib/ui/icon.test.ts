import { render } from '@testing-library/svelte';
import type { ComponentProps } from 'svelte';
import { describe, expect, it } from 'vitest';
import Pin from '@lucide/svelte/icons/pin';
import Icon from './Icon.svelte';
import { ICON_NAMES } from './icons';

type Fs = { readFileSync(path: string, encoding: 'utf8'): string };
const { readFileSync } = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule(
  'node:fs',
) as Fs;
const uiRoot = decodeURIComponent(new URL(import.meta.url).pathname).replace(/^\/([A-Za-z]:)/, '$1').replace(/src\/lib\/ui\/[^/]+$/, '');

function svgOf(container: HTMLElement): SVGSVGElement {
  const svgs = container.querySelectorAll('svg');
  expect(svgs).toHaveLength(1);
  return svgs[0] as SVGSVGElement;
}

describe('@lucide/svelte dependency', () => {
  it('is pinned to an exact version and recorded in the lockfile', () => {
    const pkg = JSON.parse(readFileSync(`${uiRoot}package.json`, 'utf8')) as {
      dependencies?: Record<string, string>;
      devDependencies?: Record<string, string>;
    };
    const version = pkg.dependencies?.['@lucide/svelte'] ?? pkg.devDependencies?.['@lucide/svelte'];
    expect(version).toMatch(/^\d+\.\d+\.\d+$/);

    const lock = readFileSync(`${uiRoot}pnpm-lock.yaml`, 'utf8');
    expect(lock).toContain('@lucide/svelte');
    expect(lock).toContain(`${version}`);
  });
});

describe('Icon', () => {
  it('renders the Lucide glyph for the given name', () => {
    const lucide = svgOf(render(Pin).container);
    const ours = svgOf(render(Icon, { props: { name: 'pin', size: 14 } }).container);
    expect(ours.innerHTML).toBe(lucide.innerHTML);
  });

  it('uses stroke 1.75 at normal sizes', () => {
    const svg = svgOf(render(Icon, { props: { name: 'pin', size: 14 } }).container);
    expect(svg.getAttribute('stroke-width')).toBe('1.75');
    expect(svg.getAttribute('width')).toBe('14');
    expect(svg.getAttribute('height')).toBe('14');
  });

  it('defaults to 16 px with stroke 1.75', () => {
    const svg = svgOf(render(Icon, { props: { name: 'search' } }).container);
    expect(svg.getAttribute('width')).toBe('16');
    expect(svg.getAttribute('stroke-width')).toBe('1.75');
  });

  it('uses stroke 2.3 below 13 px', () => {
    const svg = svgOf(render(Icon, { props: { name: 'pin', size: 12 } }).container);
    expect(svg.getAttribute('stroke-width')).toBe('2.3');
  });

  it('keeps stroke 1.75 at exactly 13 px', () => {
    const svg = svgOf(render(Icon, { props: { name: 'pin', size: 13 } }).container);
    expect(svg.getAttribute('stroke-width')).toBe('1.75');
  });

  it('uses stroke 2 on a coloured tile', () => {
    const svg = svgOf(render(Icon, { props: { name: 'play', size: 16, onTile: true } }).container);
    expect(svg.getAttribute('stroke-width')).toBe('2');
  });

  it('is hidden from assistive tech without a label', () => {
    const svg = svgOf(render(Icon, { props: { name: 'pin', size: 14 } }).container);
    expect(svg.getAttribute('aria-hidden')).toBe('true');
  });

  it('is an accessible image when labelled', () => {
    const { getByRole } = render(Icon, { props: { name: 'copy', label: 'Copy' } });
    const img = getByRole('img', { name: 'Copy' });
    expect(img.tagName.toLowerCase()).toBe('svg');
    expect(img.getAttribute('aria-hidden')).not.toBe('true');
  });

  it('renders every name in ICON_NAMES', () => {
    for (const name of ICON_NAMES) {
      const { container, unmount } = render(Icon, { props: { name } });
      expect(container.querySelector('svg')?.childElementCount ?? 0, name).toBeGreaterThan(0);
      unmount();
    }
  });

  it('only accepts names from ICON_NAMES', () => {
    const accepted: readonly string[] = ICON_NAMES;
    expect(accepted).not.toContain('not-an-icon');
    // @ts-expect-error unknown icon names are a type error
    const bad: ComponentProps<typeof Icon> = { name: 'not-an-icon' };
    expect(bad).toBeDefined();
  });
});

describe('ICON_NAMES', () => {
  it('covers the design hand-off icon table', () => {
    const required = [
      'search', 'code-xml', 'sparkles', 'panel-right', 'panel-left', 'copy',
      'arrow-down-to-line', 'bookmark', 'arrow-left-right', 'share', 'folder',
      'git-branch', 'pin', 'shield-check', 'play', 'triangle-alert',
      'x', 'chevron-down', 'chevron-right', 'plus', 'minus', 'pencil', 'eye',
      'eye-off', 'grip-vertical', 'trash-2', 'external-link', 'wrap-text',
      'settings', 'lock', 'cookie', 'terminal', 'layers', 'panel-bottom',
      'circle-alert', 'undo-2', 'folder-open', 'globe', 'send', 'puzzle',
    ];
    expect([...ICON_NAMES]).toEqual(expect.arrayContaining(required));
    expect(new Set(ICON_NAMES).size).toBe(ICON_NAMES.length);
  });
});
