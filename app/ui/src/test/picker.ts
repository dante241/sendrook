// Drives a `MenuPopUp` (the kind picker at the start of every request line) as a user does: click the
// face, read or click a row of the list that opens under it.

import { fireEvent, waitFor } from '@testing-library/svelte';

/** The pop-up face: the element of `testid` in `root` (a `MenuPopUp` button). */
export function pickerFace(testid: string, root: ParentNode = document): HTMLButtonElement {
  const el = root.querySelector<HTMLButtonElement>(`[data-testid="${testid}"]`);
  if (!el) throw new Error(`no pop-up ${testid}`);
  return el;
}

/** Test ids of the kind picker in each editor (HTTP's reads the method). */
const KIND_FACES = ['method-select', 'graphql-kind', 'grpc-kind', 'mcp-kind', 'soap-kind', 'realtime-request-kind'];

/** The kind picker of the request pane, whichever editor shows. */
export function kindFace(): HTMLButtonElement {
  const el = document.querySelector<HTMLButtonElement>(
    KIND_FACES.map((id) => `[data-testid="request-pane"] [data-testid="${id}"]`).join(', '),
  );
  if (!el) throw new Error('no kind picker in the request pane');
  return el;
}

/** The text on the face. */
export function faceLabel(face: HTMLElement): string {
  return face.querySelector('.face')?.textContent?.trim() ?? '';
}

/** The open list of `face`, opening it by a click when closed. */
export async function openList(face: HTMLElement): Promise<HTMLElement> {
  if (face.getAttribute('aria-expanded') !== 'true') await fireEvent.click(face);
  return waitFor(() => {
    const list = document.getElementById(face.getAttribute('aria-controls') ?? '');
    if (!list) throw new Error('the list did not open');
    return list;
  });
}

/** The list's rows in order: a group header as `# <label>`, an option by its label (`✓ ` before the current). */
export async function listRows(face: HTMLElement): Promise<string[]> {
  const list = await openList(face);
  const rows = [...list.querySelectorAll<HTMLElement>('[role="option"], .mh')].map((el) =>
    el.classList.contains('mh') ? `# ${el.textContent?.trim()}` : `${el.getAttribute('aria-current') ? '✓ ' : ''}${el.textContent?.trim()}`,
  );
  await fireEvent.keyDown(face, { key: 'Escape' });
  return rows;
}

/** The option labels of the list, headers left out. */
export async function listLabels(face: HTMLElement): Promise<string[]> {
  return (await listRows(face)).filter((r) => !r.startsWith('# ')).map((r) => r.replace(/^✓ /, ''));
}

/** Opens the list and clicks the option reading `label`. */
export async function choose(face: HTMLElement, label: string): Promise<void> {
  const list = await openList(face);
  const option = [...list.querySelectorAll<HTMLElement>('[role="option"]')].find((o) => o.textContent?.trim() === label);
  if (!option) throw new Error(`no option ${label}`);
  await fireEvent.click(option);
}
