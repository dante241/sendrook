import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import Empty from '../../ui/Empty.svelte';
import Segmented from '../../ui/Segmented.svelte';

afterEach(cleanup);

const MODES = [
  { value: 'pretty', labelKey: 'viewer-mode-pretty', testid: 'view-pretty' },
  { value: 'raw', labelKey: 'viewer-mode-raw', testid: 'view-raw' },
  { value: 'hex', labelKey: 'viewer-mode-hex' },
] as const;

describe('Segmented', () => {
  it('presses exactly the option matching the value, inside a named group', () => {
    render(Segmented, { options: MODES, value: 'raw', label: 'View mode', onchange: () => {} });
    const group = screen.getByRole('group', { name: 'View mode' });
    const pressed = [...group.querySelectorAll('button')].filter((b) => b.getAttribute('aria-pressed') === 'true');
    expect(pressed.map((b) => b.textContent?.trim())).toEqual(['Raw']);
    expect(screen.getByTestId('view-pretty').getAttribute('aria-pressed')).toBe('false');
  });

  it('reports the chosen option value, not its label', async () => {
    const onchange = vi.fn();
    render(Segmented, { options: MODES, value: 'pretty', label: 'View mode', onchange });
    await fireEvent.click(screen.getByRole('button', { name: 'Hex' }));
    expect(onchange).toHaveBeenCalledExactlyOnceWith('hex');
  });

  it('puts only the pressed option in the Tab order', () => {
    render(Segmented, { options: MODES, value: 'raw', label: 'View mode', onchange: () => {} });
    const buttons = [...screen.getByRole('group').querySelectorAll('button')];
    expect(buttons.map((b) => b.tabIndex)).toEqual([-1, 0, -1]);
  });

  it.each([
    ['ArrowRight', 'raw', 'hex'],
    ['ArrowDown', 'raw', 'hex'],
    ['ArrowLeft', 'raw', 'pretty'],
    ['ArrowUp', 'raw', 'pretty'],
    ['ArrowRight', 'hex', 'pretty'],
    ['ArrowLeft', 'pretty', 'hex'],
    ['Home', 'hex', 'pretty'],
    ['End', 'pretty', 'hex'],
  ])('%s from %s selects and focuses %s', async (key, from, to) => {
    const onchange = vi.fn();
    const { rerender } = render(Segmented, { options: MODES, value: from, label: 'View mode', onchange });
    const group = screen.getByRole('group');
    const button = (v: string) => group.querySelectorAll('button')[MODES.findIndex((m) => m.value === v)];
    button(from).focus();
    await fireEvent.keyDown(button(from), { key });
    expect(onchange).toHaveBeenCalledExactlyOnceWith(to);
    await rerender({ value: to });
    await waitFor(() => expect(document.activeElement).toBe(button(to)));
    expect(button(to).tabIndex).toBe(0);
    expect(button(from).tabIndex).toBe(-1);
  });

  it('leaves other keys and modified arrows alone', async () => {
    const onchange = vi.fn();
    render(Segmented, { options: MODES, value: 'raw', label: 'View mode', onchange });
    const raw = screen.getByRole('button', { name: 'Raw' });
    await fireEvent.keyDown(raw, { key: 'a' });
    await fireEvent.keyDown(raw, { key: 'ArrowRight', metaKey: true });
    expect(onchange).not.toHaveBeenCalled();
  });
});

describe('Empty', () => {
  it('passes test ids and aria attributes through to the message container', () => {
    render(Empty, { children: createRawSnippet(() => ({ render: () => '<span>Sending…</span>' })), 'data-testid': 'resp-sending', 'aria-busy': 'true' });
    const el = screen.getByTestId('resp-sending');
    expect(el.getAttribute('aria-busy')).toBe('true');
    expect(el.textContent).toContain('Sending…');
  });

  it('marks the error tone and renders the action below the message', () => {
    const action = createRawSnippet(() => ({ render: () => '<button>Retry</button>' }));
    render(Empty, { children: createRawSnippet(() => ({ render: () => '<span>Request failed</span>' })), tone: 'error', action, 'data-testid': 'state' });
    const el = screen.getByTestId('state');
    expect(el.classList.contains('error')).toBe(true);
    expect(el.querySelector('button')?.textContent).toBe('Retry');
  });
});
