// The main window asking which version to keep: `Post JSON` has unsaved edits (its body and the
// X-Api-Key header) and a pull just changed its file on disk (its URL and timeout).
import type { Request_Serialize } from '../../lib/bindings';
import { emitEvent } from '../../test/ipc-mock';
import { foldResponseHeaders, openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'conflict-alert',
  async setup(ctx) {
    const id = ctx.data.activeTab;
    const mine = ctx.data.requests[id];
    const base: Request_Serialize = {
      ...mine,
      headers: (mine.headers ?? []).filter((h) => h.key !== 'X-Api-Key'),
      body: { type: 'raw', lang: 'json', text: '{\n  "name": "Sendrook"\n}' },
    } as Request_Serialize;
    const disk: Request_Serialize = { ...base, url: '{{baseUrl}}/anything', settings: { ...base.settings, timeout_ms: 5000 } };
    ctx.mockIpc({
      request_conflict_versions: () => ({ file: 'post-json.req.yaml', base, disk, mine }),
    });
    await openMainWindow(ctx, { send: true });
    await foldResponseHeaders();
    await emitEvent('workspace://changed', {
      tree: ctx.data.tree,
      changed: [id],
      removed: [],
      conflicts: [[id, 'ChangedOnDisk']],
      active_env: ctx.data.environments.active,
      vars_revision: ctx.data.environments.revision,
    });
  },
} satisfies FixtureScreenModule;
