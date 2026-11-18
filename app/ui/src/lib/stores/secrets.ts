import type { SecretScope } from '../bindings';
import { ipc } from '../ipc';

/**
 * Secret variable values, kept by the engine's secret store. Nothing here holds a value: each call
 * hands it to the engine (or back to the caller) and forgets it.
 */
export const secrets = {
  /** Stores `value` as secret `key` of `scope`. */
  async set(scope: SecretScope, key: string, value: string): Promise<void> {
    await ipc.call('secret_set', { scope, key, value });
  },
  /** The value of secret `key` of `scope`; `null` when none is set. */
  reveal(scope: SecretScope, key: string): Promise<string | null> {
    return ipc.call('secret_reveal', { scope, key });
  },
  /** Unlocks the secret store with `passphrase`; fails with `secret.bad_passphrase` when it is wrong. */
  async unlock(passphrase: string): Promise<void> {
    await ipc.call('secret_unlock', { passphrase });
  },
};
