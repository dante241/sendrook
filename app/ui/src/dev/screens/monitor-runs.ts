// The Monitors section of the load test window with `Health check` chosen: its five recorded runs,
// newest first, ending failed, passed, errored, cancelled and passed, one of them over a minute long.
import type { RunRecordOutcome, RunRecordSummary_Serialize } from '../../lib/bindings';
import { loadtest } from '../../lib/stores/loadtest';
import { shown } from '../main-window';
import type { FixtureContext, FixtureScreenModule } from '../fixture';
import type { FixtureHandlers } from '../fixture-data';
import { at, HEALTH, loadTestWindow, WS } from './loadtest';

const run = (n: number, h: number, m: number, outcome: RunRecordOutcome, durationUs: number, passed: number, failed: number): RunRecordSummary_Serialize => ({
  id: `01HXMON0HEALTHRUN0000000${n}0`,
  workspace_id: WS,
  kind: 'collection',
  source: 'monitor',
  monitor_id: HEALTH,
  target_name: 'Auth › Me',
  environment_name: 'Production',
  started_unix_ms: at(h, m),
  duration_us: durationUs,
  outcome,
  passed,
  failed,
  errors: outcome === 'error' ? 1 : 0,
});

export const RUNS: RunRecordSummary_Serialize[] = [
  run(1, 23, 0, 'failed', 1_840_000, 3, 1),
  run(2, 22, 45, 'passed', 412_000, 4, 0),
  run(3, 22, 30, 'error', 30_012_000, 0, 0),
  run(4, 22, 15, 'cancelled', 72_500_000, 2, 0),
  run(5, 22, 0, 'passed', 398_000, 4, 0),
];

/** Opens the window with `extra` on top of its data and chooses `Health check`, whose runs are `RUNS`. */
export async function monitorRuns(ctx: FixtureContext, extra: FixtureHandlers = {}): Promise<void> {
  await loadTestWindow(ctx, { run_history_list: () => RUNS, ...extra });
  loadtest.setSection('monitors', HEALTH);
  await shown('[data-testid="monitor-runs"] tbody tr');
}

export default {
  root: 'monitor-runs',
  setup: (ctx) => monitorRuns(ctx),
} satisfies FixtureScreenModule;
