// The newest run of `Health check` opened below its runs table: it failed on Production, with `GET Me`
// answering 404 on two failed tests and `GET Profile` stopped by a script error before it was sent.
import type { RunRecord_Serialize } from '../../lib/bindings';
import { ERRORED_CREATE, FAILED_GET, GET, runItem, runIteration, runReport } from '../../lib/components/runner/runner-fixtures';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';
import { monitorRuns, RUNS } from './monitor-runs';

const RECORD = {
  summary: { ...RUNS[0], errors: 1 },
  report: {
    kind: 'collection',
    report: runReport(
      [
        runIteration(0, [
          runItem(GET, 182, { ...FAILED_GET, name: 'Me', url: 'https://api.example.com/me' }),
          runItem(GET, 96, { ...ERRORED_CREATE, name: 'Profile', method: 'GET', status: null }),
        ]),
      ],
      { environment: 'Production' },
    ),
  },
  error: null,
} as RunRecord_Serialize;

export default {
  root: 'run-record-view',
  async setup(ctx) {
    await monitorRuns(ctx, { run_history_get: () => RECORD });
    (await shown('[data-testid="monitor-runs"] tbody tr'))?.click();
  },
} satisfies FixtureScreenModule;
