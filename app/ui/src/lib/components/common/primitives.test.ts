import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import EmptyState from './EmptyState.svelte';
import Segmented from './Segmented.svelte';

afterEach(cleanup);

const MODES = [
  { value: 'pretty', label: 'Pretty', testid: 'view-pretty' },
  { value: 'raw', label: 'Raw', testid: 'view-raw' },
  { value: 'hex', label: 'Hex' },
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
});

describe('EmptyState', () => {
  it('passes test ids and aria attributes through to the message container', () => {
    render(EmptyState, { message: 'Sending…', 'data-testid': 'resp-sending', 'aria-busy': 'true' });
    const el = screen.getByTestId('resp-sending');
    expect(el.getAttribute('aria-busy')).toBe('true');
    expect(el.textContent).toContain('Sending…');
  });

  it('marks the error tone and renders the action below the message', () => {
    const action = createRawSnippet(() => ({ render: () => '<button>Retry</button>' }));
    render(EmptyState, { message: 'Request failed', tone: 'error', action, 'data-testid': 'state' });
    const el = screen.getByTestId('state');
    expect(el.classList.contains('error')).toBe(true);
    expect(el.querySelector('button')?.textContent).toBe('Retry');
  });
});
