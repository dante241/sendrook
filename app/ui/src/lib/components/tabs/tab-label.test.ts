// A request tab still named like a new request shows its URL path; the tooltip keeps the real name.

import { cleanup, render } from '@testing-library/svelte';
import { afterEach, expect, it } from 'vitest';
import { mockCommands } from '../../../test/ipc-mock';
import type { TreeNode_Serialize, WorkspaceTree_Serialize } from '../../bindings';
import { tabs } from '../../stores/tabs';
import { workspace } from '../../stores/workspace';
import TabBar from './TabBar.svelte';

const request = (id: string, name: string, url: string): TreeNode_Serialize => ({
  id,
  kind: 'Request',
  name,
  method: 'GET',
  url,
  request_kind: 'http',
  children: [],
});

const TREE: WorkspaceTree_Serialize = {
  root: '/w',
  name: 'Labels',
  read_only: false,
  nodes: [
    request('01HXTABLBL0000000000000RA1', 'New request', '{{base}}/a'),
    request('01HXTABLBL0000000000000RB1', 'New request', 'https://x.io/b?q=1'),
    request('01HXTABLBL0000000000000RC1', 'Login', '{{base}}/login'),
  ],
};

afterEach(() => {
  cleanup();
  tabs.restore([], null);
  workspace.reset();
});

it('labels default-named tabs by URL path and keeps renamed ones, with the real name as tooltip', () => {
  mockCommands({ workspace_local_set: () => null });
  workspace.adopt(TREE);
  tabs.restore([], null);
  for (const n of TREE.nodes) tabs.openPinned(n.id);
  render(TabBar);
  const shown = [...document.querySelectorAll<HTMLElement>('[data-testid="tab"]')].map((el) => [
    el.querySelector('.t')?.textContent,
    el.title,
  ]);
  expect(shown).toEqual([
    ['/a', 'New request'],
    ['/b?q=1', 'New request'],
    ['Login', 'Login'],
  ]);
});
