// Sending into an untrusted workspace: `sendWithTrust` turns `workspace.trust_required` into the trust
// Alert, records the answer with `workspace_trust_set` and sends again at most once.
//
// | Clause  | Tests |
// | AC-22.d | Trust (click or Enter) sets trust, then sends again exactly once; at most one resend |
// | AC-22.e | Don't Run Scripts (click or Esc) sets deny, then sends again; the status bar shows the skip warning |
// | AC-22.f | Review Scripts… sends nothing and opens the collection settings on Scripts |
// | AC-22.g | after Deny, later sends in the session ask nothing |
//
// Names follow the shared contract (TrustAlert props, sendWithTrust, trust-alert-* / workspace-trust-* testids,
// trust.ftl / workspace.ftl / workspaces.ftl keys) and testids already in the code (wss-row, ws-recent-item,
// welcome-recent-item with data-path).

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import {
  arg,
  callCount,
  emitEvent,
  errorInfo,
  ipcLog,
  lastCall,
  one,
  openRequest,
  press,
  sendActive,
} from '../tests/acceptance/harness';
import { trCode } from '../tests/acceptance/m2/helpers';
import { warning } from '../tests/acceptance/m3/helpers';
import { calledTimes, find, gone, lastArg, settle, statusMessage, text } from '../tests/acceptance/m4r/helpers';
import { ID, bootTrust, on, testsView, trustAlert, trustRequired, trustState } from '../tests/acceptance/m5a/helpers';

const trustModules = import.meta.glob<{ sendWithTrust(send: () => Promise<void>): Promise<void> }>('./lib/trust.ts');

async function sendWithTrust(send: () => Promise<void>): Promise<void> {
  const load = trustModules['./lib/trust.ts'];
  if (!load) throw new Error('lib/trust.ts does not exist');
  return (await load()).sendWithTrust(send);
}

/** Boots an untrusted workspace, sends `List users` and waits for the Alert. */
async function asked(): Promise<HTMLElement> {
  await bootTrust(trustState());
  await openRequest(ID.list, true);
  await sendActive();
  return trustAlert();
}

const lastIndex = (cmd: string) => ipcLog.lastIndexOf(cmd);

function keyTarget(alert: HTMLElement): HTMLElement {
  const active = document.activeElement as HTMLElement | null;
  return active && alert.contains(active) ? active : alert;
}

describe('sendWithTrust', () => {
  it('Trust records the decision, then sends again exactly once', async () => {
    const alert = await asked();
    await fireEvent.click(await find('trust-alert-trust', alert));
    await calledTimes('workspace_trust_set', 1);
    expect(lastArg('workspace_trust_set', 'decision')).toBe('trust');
    await calledTimes('request_send', 2);
    expect(lastIndex('workspace_trust_set')).toBeLessThan(lastIndex('request_send'));
    await gone('trust-alert');
  });

  it('Enter in the Alert is Trust', async () => {
    const alert = await asked();
    press('Enter', {}, keyTarget(alert));
    await calledTimes('workspace_trust_set', 1);
    expect(lastArg('workspace_trust_set', 'decision')).toBe('trust');
    await calledTimes('request_send', 2);
  });

  it('sends again at most once, even when the second send asks again', async () => {
    await bootTrust(trustState({ state: 'trusted' }));
    let sends = 0;
    const done = sendWithTrust(async () => {
      sends += 1;
      throw trustRequired();
    }).catch(() => undefined);
    await fireEvent.click(await find('trust-alert-trust', await trustAlert()));
    await done;
    await settle();
    expect(sends).toBe(2);
    expect(one('trust-alert')).toBeNull();
  });

  it('passes any other error through without asking', async () => {
    await bootTrust(trustState({ state: 'trusted' }));
    let sends = 0;
    const failure = errorInfo('http.timeout', { ms: '30000' });
    await expect(
      sendWithTrust(async () => {
        sends += 1;
        throw failure;
      }),
    ).rejects.toMatchObject({ code: 'http.timeout' });
    expect(sends).toBe(1);
    expect(one('trust-alert')).toBeNull();
  });

  it("Don't Run Scripts records deny, sends again and the status bar says scripts were skipped", async () => {
    const alert = await asked();
    await fireEvent.click(await find('trust-alert-deny', alert));
    await calledTimes('workspace_trust_set', 1);
    expect(lastArg('workspace_trust_set', 'decision')).toBe('deny');
    await calledTimes('request_send', 2);
    expect(lastIndex('workspace_trust_set')).toBeLessThan(lastIndex('request_send'));
    const tab = arg(lastCall('request_send'), 'tab_id');
    void emitEvent(`response://${tab}`, 'Started');
    void emitEvent(`response://${tab}`, {
      Completed: testsView([], { warnings: [warning('script.skipped_untrusted', { count: '5' })] }),
    });
    await waitFor(async () =>
      expect(text(await statusMessage())).toContain(trCode('en', 'script.skipped_untrusted', { count: 5 })),
    );
  });

  it("Escape in the Alert is Don't Run Scripts", async () => {
    const alert = await asked();
    press('Escape', {}, keyTarget(alert));
    await calledTimes('workspace_trust_set', 1);
    expect(lastArg('workspace_trust_set', 'decision')).toBe('deny');
    await calledTimes('request_send', 2);
  });

  it('Review Scripts… sends nothing and opens the collection settings on Scripts', async () => {
    const alert = await asked();
    await fireEvent.click(await find('trust-alert-review', alert));
    const dlg = await find('item-config-dialog');
    await waitFor(() => expect(lastArg('item_config_get', 'id')).toBe(ID.users));
    await waitFor(() => expect(on(one('item-config-section-scripts', dlg))).toBe(true));
    await find('scripts-panel', dlg);
    await settle();
    expect(callCount('request_send')).toBe(1);
  });

  it('after Deny, the next send in the session asks nothing', async () => {
    const alert = await asked();
    await fireEvent.click(await find('trust-alert-deny', alert));
    await calledTimes('request_send', 2);
    await gone('trust-alert');
    press('Enter', { mod: true });
    await calledTimes('request_send', 3);
    expect(one('trust-alert')).toBeNull();
  });
});
