import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { toasts } from '../../stores/toasts';
import Toasts from './Toasts.svelte';

const timeout = { code: 'http.timeout', message: 'socket idle after 30000 ms', detail: { timeout_ms: '30000' } };

afterEach(() => {
  toasts.clear();
  cleanup();
});

describe('toast region', () => {
  it('marks the toast container with the toast-stack testid', async () => {
    render(Toasts);
    toasts.error(timeout);
    toasts.info('app-toast-details');
    const stack = await waitFor(() => screen.getByTestId('toast-stack'));
    expect(stack.querySelectorAll('[data-testid="toast"]')).toHaveLength(2);
  });

  it('lets the user select the expanded error details', async () => {
    render(Toasts);
    toasts.error(timeout);
    await fireEvent.click(await waitFor(() => screen.getByTestId('toast-details')));
    const message = await waitFor(() => screen.getByText(timeout.message, { exact: true }));
    const selectable = message.closest('[data-selectable]');
    expect(selectable).not.toBeNull();
    expect(selectable!.textContent).toContain(timeout.code);
  });
});
