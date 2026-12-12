// The Runner window on the workspace `Team API`, set up as in the mockup: five requests with
// Cancel order unticked, Staging, 3 iterations, 200 ms delay, `customers.csv · 3 rows`, and the
// matching CI line. The results side comes with the run itself.
import { get } from 'svelte/store';
import RunnerWindow from '../../RunnerWindow.svelte';
import { CANCEL, envSnapshot, runnerHandlers, TEAM_API_PLAN } from '../../lib/components/runner/runner-fixtures';
import { run } from '../../lib/stores/run';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

const DATA = '/w/customers.csv';

export default {
  root: 'runner-window',
  async setup(ctx) {
    // Theme, language and window come from the shared sample data, the runner's own commands from its fixture.
    const handlers = runnerHandlers({ plan: TEAM_API_PLAN, dirty: [], env: envSnapshot() });
    for (const shared of ['app_info', 'settings_get', 'plugin:window|show']) delete handlers[shared];
    ctx.mockIpc({ ...handlers, run_data_load: () => ({ name: 'customers.csv', rows: 3 }) });
    ctx.mount(RunnerWindow, {});
    await shown(`[data-testid="runner-order-row"][data-id="${CANCEL}"]`);
    for (let i = 0; i < 60 && get(run).environments.length === 0; i++) await new Promise((r) => setTimeout(r, 50));
    run.toggle(CANCEL, false);
    run.set('iterations', '3');
    run.set('delay', '200');
    await run.loadData(DATA);
    await shown('[data-testid="runner-data-file"]');
  },
} satisfies FixtureScreenModule;
