// The "Same run in CI" line: the `sendrook run` command that repeats the runner's setup. Only options
// that differ from the CLI's defaults are written; reports are JUnit and JSON (no HTML report yet).

export interface CiInput {
  /** `RunPlan.target_path`: the target on disk relative to the workspace root (`.` = workspace). */
  target_path: string;
  environment: string | null;
  iterations: number;
  delay_ms: number;
  /** The data file relative to the workspace root, or as picked when outside it. */
  data_file: string | null;
  /** Rows of the data file; unused without one. */
  data_rows: number;
  stop_on_failure: boolean;
}

/** `arg` as one shell word: quoted when it holds a space, a quote or another shell character. */
function word(arg: string): string {
  return /^[\w@%+=:,./-]+$/.test(arg) ? arg : `"${arg.replace(/(["\\$`])/g, '\\$1')}"`;
}

export function ciCommand(input: CiInput): string {
  const parts = ['sendrook', 'run', word(input.target_path)];
  if (input.environment !== null) parts.push('--env', word(input.environment));
  // Without `--iterations` the CLI runs once per data row, or once without data.
  const cliIterations = input.data_file !== null ? input.data_rows : 1;
  if (input.iterations !== cliIterations) parts.push('--iterations', String(input.iterations));
  if (input.delay_ms > 0) parts.push('--delay-request', String(input.delay_ms));
  if (input.data_file !== null) parts.push('--data', word(input.data_file));
  if (input.stop_on_failure) parts.push('--bail');
  parts.push('--reporter', 'junit,json');
  return parts.join(' ');
}
