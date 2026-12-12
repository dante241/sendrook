import { describe, expect, it } from 'vitest';
import { ciCommand, type CiInput } from './ci-hint';
import { ORDERS_PLAN, TEAM_API_PLAN } from './runner-fixtures';

const defaults = (target_path: string): CiInput => ({
  target_path,
  environment: null,
  iterations: 1,
  delay_ms: 0,
  data_file: null,
  stop_on_failure: false,
});

describe('ciCommand', () => {
  it('ac20_a_workspace_example_with_every_option', () => {
    const input: CiInput = { ...defaults('.'), environment: 'Staging', iterations: 3, delay_ms: 200, data_file: 'customers.csv' };
    expect(ciCommand(input)).toBe(
      'sendrook run . --env Staging --iterations 3 --delay-request 200 --data customers.csv --reporter junit,json',
    );
  });

  it('ac20_a_gui_fixture_targets_run_plan_target_path', () => {
    const input: CiInput = {
      ...defaults(TEAM_API_PLAN.target_path),
      environment: 'Staging',
      iterations: 3,
      delay_ms: 200,
      data_file: 'customers.csv',
    };
    expect(ciCommand(input)).toBe(
      'sendrook run . --env Staging --iterations 3 --delay-request 200 --data customers.csv --reporter junit,json',
    );
  });

  it('ac20_b_defaults_leave_only_target_and_reporter', () => {
    expect(ciCommand(defaults(ORDERS_PLAN.target_path))).toBe('sendrook run collections/shop/orders --reporter junit,json');
    expect(ciCommand(defaults('.'))).toBe('sendrook run . --reporter junit,json');
  });

  it('ac20_b_arguments_with_spaces_are_quoted', () => {
    expect(ciCommand({ ...defaults('.'), data_file: 'my data.csv' })).toBe(
      'sendrook run . --data "my data.csv" --reporter junit,json',
    );
    expect(ciCommand({ ...defaults('.'), environment: 'Local Dev' })).toBe(
      'sendrook run . --env "Local Dev" --reporter junit,json',
    );
  });

  it('ac20_b_iterations_shown_only_above_one_and_delay_only_above_zero', () => {
    expect(ciCommand({ ...defaults('.'), iterations: 2 })).toBe('sendrook run . --iterations 2 --reporter junit,json');
    expect(ciCommand({ ...defaults('.'), delay_ms: 1 })).toBe('sendrook run . --delay-request 1 --reporter junit,json');
  });

  it('ac20_c_stop_on_first_failure_adds_bail_and_never_html', () => {
    const all: CiInput = {
      ...defaults('.'),
      environment: 'Staging',
      iterations: 3,
      delay_ms: 200,
      data_file: 'customers.csv',
      stop_on_failure: true,
    };
    expect(ciCommand(all)).toBe(
      'sendrook run . --env Staging --iterations 3 --delay-request 200 --data customers.csv --bail --reporter junit,json',
    );
    expect(ciCommand({ ...defaults('.'), stop_on_failure: true })).toBe('sendrook run . --bail --reporter junit,json');
    for (const input of [all, defaults('.')]) expect(ciCommand(input)).not.toContain('html');
  });
});
