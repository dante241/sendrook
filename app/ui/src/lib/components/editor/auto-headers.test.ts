// The automatic headers rows shared by the HTTP and SOAP editors' headers tables.

import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { AutoHeader_Serialize } from '../../bindings';
import AutoHeaders from './AutoHeaders.svelte';

const ROWS: AutoHeader_Serialize[] = [
  { name: 'Content-Type', value: 'text/xml; charset=utf-8', disabled: true, overridden: false },
  { name: 'SOAPAction', value: '"urn:Convert"', disabled: false, overridden: false },
];

function mount(disabled: string[]) {
  const onchange = vi.fn();
  const table = document.body.appendChild(document.createElement('table'));
  render(AutoHeaders, { target: table, props: { id: 'auto-r1', rows: ROWS, describe: false, disabled, open: true, onchange } });
  const box = (name: string) => table.querySelector<HTMLInputElement>(`tr[data-name="${name}"] input[type="checkbox"]`)!;
  return { onchange, box };
}

afterEach(() => {
  cleanup();
  document.body.innerHTML = '';
});

describe('AutoHeaders', () => {
  it('a row checkbox turns its header back on matching the name in any case, or off by its name', async () => {
    const { onchange, box } = mount(['content-type']);
    expect(box('Content-Type').checked).toBe(false);
    await fireEvent.change(box('Content-Type'));
    expect(onchange).toHaveBeenLastCalledWith([]);
    await fireEvent.change(box('SOAPAction'));
    expect(onchange).toHaveBeenLastCalledWith(['content-type', 'SOAPAction']);
  });
});
