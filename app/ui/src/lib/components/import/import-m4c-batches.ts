// `ImportBatch` values shaped like the generated bindings for the many-source Import sheet tests: the artboard's
// batch (four picked paths, six sources, six rows), a pasted batch, one source per format and a commit report.
import type { Json } from '../../../../tests/acceptance/harness';

export const BATCH_ID = '01HXIMPM4C000000000000B001';
export const REVISION = 7;
const DL = '/Users/ann/Downloads';

/** The four paths the artboard's batch came from. */
export const PICKED = [`${DL}/team`, `${DL}/auth`, `${DL}/swagger.json`, `${DL}/checkout.har`];

export function item(
  key: string,
  kind: 'collection' | 'environment' | 'globals',
  name: string,
  patch: Json = {},
): Json {
  return {
    key,
    kind,
    name,
    rename: null,
    folders: 0,
    requests: 0,
    variables: 0,
    included_default: true,
    ...patch,
  };
}

export function source(path: string, name: string, format: string | null, items: Json[], patch: Json = {}): Json {
  return {
    path,
    name,
    files: 1,
    format,
    error: null,
    items,
    examples: 0,
    scripts: 0,
    secrets: 0,
    warnings: [],
    ...patch,
  };
}

export function batch(sources: Json[], patch: Json = {}): Json {
  return {
    id: BATCH_ID,
    inputs: 4,
    sources,
    secret_names: [],
    warnings: [],
    ...patch,
  };
}

export function warning(code: string, args: Record<string, string>): Json {
  return { code, message: `${code} message`, args };
}

export const AUTH_UNSUPPORTED = warning('import.auth_unsupported', {
  location: 'Team API / Auth / Refresh token',
  kind: 'hawk',
});
export const ENV_RENAMED = warning('import.env_renamed', {
  from: 'dev',
  to: 'Development (2)',
});
export const FORM_FILE = warning('import.swagger_form_file', {
  location: 'paths./pet/{petId}/uploadImage',
});
export const FILE_SKIPPED = warning('import.file_skipped', {
  file: 'notes.txt',
  reason: 'unknown_format',
});

/** The artboard's batch: HAR not included by default, 36 + 12 + 19 = 67 requests selected. */
export function artboardBatch(): Json {
  return batch(
    [
      source(
        `${DL}/team/team.postman_collection.json`,
        'team.postman_collection.json',
        'postman_collection',
        [
          item('k-team', 'collection', 'Team API', {
            folders: 3,
            requests: 36,
          }),
        ],
        {
          scripts: 10,
          examples: 6,
          secrets: 4,
          warnings: [AUTH_UNSUPPORTED],
        },
      ),
      source(
        `${DL}/team/dev.postman_environment.json`,
        'dev.postman_environment.json',
        'postman_environment',
        [
          item('k-dev', 'environment', 'dev', {
            rename: 'Development (2)',
            variables: 2,
          }),
        ],
        {
          warnings: [ENV_RENAMED],
        },
      ),
      source(`${DL}/team/globals.postman_globals.json`, 'globals.postman_globals.json', 'postman_globals', [
        item('k-globals', 'globals', 'Globals', { variables: 5 }),
      ]),
      source(`${DL}/auth`, 'auth', 'bruno', [item('k-auth', 'collection', 'Auth', { folders: 2, requests: 12 })], {
        files: 12,
        scripts: 4,
      }),
      source(
        `${DL}/swagger.json`,
        'swagger.json',
        'swagger2',
        [item('k-pet', 'collection', 'Petstore', { requests: 19 })],
        { warnings: [FORM_FILE] },
      ),
      source(`${DL}/checkout.har`, 'checkout.har', 'har', [
        item('k-har', 'collection', 'Browser session', {
          requests: 143,
          included_default: false,
        }),
      ]),
    ],
    {
      secret_names: ['accessToken', 'clientSecret', 'apiKey', 'dbPassword'],
      warnings: [FILE_SKIPPED],
    },
  );
}

/** Keys selected by default, in row order. */
export const DEFAULT_INCLUDE = ['k-team', 'k-dev', 'k-globals', 'k-auth', 'k-pet'];

export function pastedBatch(): Json {
  return batch(
    [source('', 'Pasted text', 'curl', [item('k-text', 'collection', 'cURL', { requests: 1 })], { files: 0 })],
    { inputs: 1 },
  );
}

/** One source per import format, in the order the format labels are listed; the environment has no rename. */
export function allFormatsBatch(): Json {
  const one = (format: string, kind: 'collection' | 'environment' | 'globals', name: string) =>
    source(`/x/${format}`, format, format, [
      item(`k-${format}`, kind, name, {
        requests: kind === 'collection' ? 1 : 0,
      }),
    ]);
  return batch([
    one('postman_collection', 'collection', 'Team API'),
    one('postman_environment', 'environment', 'Local'),
    one('postman_globals', 'globals', 'Globals'),
    one('bruno', 'collection', 'Auth'),
    one('swagger2', 'collection', 'Petstore'),
    one('har', 'collection', 'Session'),
    one('open_api3', 'collection', 'Orders'),
    one('insomnia4', 'collection', 'Legacy'),
    one('insomnia5', 'collection', 'Shop'),
    one('curl', 'collection', 'cURL'),
  ]);
}

export function importReport(): Json {
  return {
    created: ['01HXIMPM4C000000000000C001'],
    environments: [],
    tree: { root: '/ws', name: 'CV', read_only: false, nodes: [] },
    warnings: [],
  };
}
