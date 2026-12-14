// Loading a SOAP request's operations while an earlier load is still running.

import { get } from 'svelte/store';
import { describe, expect, it } from 'vitest';
import type { Request_Serialize, SoapServices } from '../../bindings';
import { loadOperations, soapServices } from '../../stores/soap';
import { mockCommands } from '../../../test/ipc-mock';
import { arg, calls } from '../../../../tests/acceptance/harness';

function draft(wsdl: string): Request_Serialize {
  return { name: 'Convert', kind: 'soap', soap: { wsdl } } as unknown as Request_Serialize;
}

function services(name: string): SoapServices {
  return { fetched_unix_ms: 0, services: [{ name } as unknown as SoapServices['services'][number]] };
}

describe('loadOperations', () => {
  it('a changed WSDL during a running load fetches the new WSDL and keeps its operations', async () => {
    const answers: Array<(s: SoapServices) => void> = [];
    mockCommands({ soap_operations: () => new Promise<SoapServices>((resolve) => answers.push(resolve)) });

    const old = loadOperations('req-1', false, draft('https://a.test/old?wsdl'));
    const same = loadOperations('req-1', false, draft('https://a.test/old?wsdl'));
    const fresh = loadOperations('req-1', false, draft('https://a.test/new?wsdl'));
    await new Promise((r) => setTimeout(r, 0));

    expect(same).toBe(old);
    const sent = calls('soap_operations');
    expect(sent).toHaveLength(2);
    expect((arg(sent[1], 'draft') as Request_Serialize).soap?.wsdl).toBe('https://a.test/new?wsdl');

    answers[1](services('NewService'));
    await expect(fresh).resolves.toEqual(services('NewService'));
    answers[0](services('OldService'));
    await old;
    expect(get(soapServices)['req-1']).toEqual(services('NewService'));
  });
});
