import { describe, expect, it } from 'vitest';
import { ciCommand, type CiInput } from './ci-hint';
import { ORDERS_PLAN, TEAM_API_PLAN } from './runner-fixtures';

const defaults = (target_path: string): CiInput => ({
  target_path,
  environment: null,
  iterations: 1,
  delay_ms: 0,
  data_file: null,
  data_rows: 0,
  stop_on_failure: false,
});

describe('ciCommand', () => {
  it('ac24_d_defaults_end_with_the_junit_json_html_reporter', () => {
    expect(ciCommand(defaults('.'))).toBe('sendrook run . --reporter junit,json,html');
  });

  it('ac20_a_workspace_example_with_every_option', () => {
    const input: CiInput = { ...defaults('.'), environment: 'Staging', iterations: 3, delay_ms: 200, data_file: 'customers.csv', data_rows: 3 };
    expect(ciCommand(input)).toBe(
      'sendrook run . --env Staging --delay-request 200 --data customers.csv --reporter junit,json,html',
    );
  });

  it('ac20_a_gui_fixture_targets_run_plan_target_path', () => {
    const input: CiInput = {
      ...defaults(TEAM_API_PLAN.target_path),
      environment: 'Staging',
      iterations: 3,
      delay_ms: 200,
      data_file: 'customers.csv',
      data_rows: 3,
    };
    expect(ciCommand(input)).toBe(
      'sendrook run . --env Staging --delay-request 200 --data customers.csv --reporter junit,json,html',
    );
  });

  it('ac20_b_defaults_leave_only_target_and_reporter', () => {
    expect(ciCommand(defaults(ORDERS_PLAN.target_path))).toBe('sendrook run collections/shop/orders --reporter junit,json,html');
    expect(ciCommand(defaults('.'))).toBe('sendrook run . --reporter junit,json,html');
  });

  it('ac20_b_arguments_with_spaces_are_quoted', () => {
    expect(ciCommand({ ...defaults('.'), data_file: 'my data.csv', data_rows: 1 })).toBe(
      'sendrook run . --data "my data.csv" --reporter junit,json,html',
    );
    expect(ciCommand({ ...defaults('.'), environment: 'Local Dev' })).toBe(
      'sendrook run . --env "Local Dev" --reporter junit,json,html',
    );
  });

  it('ac20_b_iterations_shown_when_the_cli_would_run_another_count_and_delay_only_above_zero', () => {
    expect(ciCommand({ ...defaults('.'), iterations: 3 })).toBe('sendrook run . --iterations 3 --reporter junit,json,html');
    const data = { ...defaults('.'), data_file: 'customers.csv', data_rows: 3 };
    expect(ciCommand({ ...data, iterations: 1 })).toBe('sendrook run . --iterations 1 --data customers.csv --reporter junit,json,html');
    expect(ciCommand({ ...data, iterations: 3 })).toBe('sendrook run . --data customers.csv --reporter junit,json,html');
    expect(ciCommand({ ...data, iterations: 5 })).toBe('sendrook run . --iterations 5 --data customers.csv --reporter junit,json,html');
    expect(ciCommand({ ...defaults('.'), delay_ms: 1 })).toBe('sendrook run . --delay-request 1 --reporter junit,json,html');
  });

  it('ac20_c_stop_on_first_failure_adds_bail', () => {
    const all: CiInput = {
      ...defaults('.'),
      environment: 'Staging',
      iterations: 3,
      delay_ms: 200,
      data_file: 'customers.csv',
      data_rows: 3,
      stop_on_failure: true,
    };
    expect(ciCommand(all)).toBe(
      'sendrook run . --env Staging --delay-request 200 --data customers.csv --bail --reporter junit,json,html',
    );
    expect(ciCommand({ ...defaults('.'), stop_on_failure: true })).toBe('sendrook run . --bail --reporter junit,json,html');
    for (const input of [all, defaults('.')]) expect(ciCommand(input).endsWith('--reporter junit,json,html')).toBe(true);
  });
});
