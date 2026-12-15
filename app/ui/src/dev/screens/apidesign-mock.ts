// The API Design window on `petstore.yaml` after its stopped `Petstore mock` failed to start: port
// 4011 is taken, so the mock bar shows `mock.port_in_use` in place of the mock's source.
import { openSpec } from '../../lib/stores/apidesign';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';
import { apiDesignWindow, MOCKS, PETSTORE, USERS_FILE } from './apidesign';

export default {
  root: 'mock-bar',
  async setup(ctx) {
    await apiDesignWindow(ctx, [USERS_FILE, PETSTORE], {
      ...MOCKS,
      mock_start: () => {
        throw { code: 'mock.port_in_use', message: 'port in use', detail: { port: 4011 } };
      },
    });
    await shown('[data-testid="mock-hit"]');
    await openSpec(PETSTORE.entry.path);
    (await shown('[data-testid="mock-bar"] [data-testid="mock-toggle"]'))?.click();
    await shown('[data-testid="mock-bar-error"]');
  },
} satisfies FixtureScreenModule;
