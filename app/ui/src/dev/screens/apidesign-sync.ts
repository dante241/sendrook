// The Sync Collection sheet of scenario S: `specs/pets.yaml` now holds `PETS_V2` and its linked
// collection `Pets API` is stale; the plan adds `Delete pet` to `Pet ops`, updates `All pets` (params)
// and the collection (base URL), keeps two edits of the user (the `All pets` name, the `Get pet`
// headers) and no longer finds `Create pet` in the spec.
import type { SyncPlan_Serialize } from '../../lib/bindings';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';
import { apiDesignWindow, clean, USERS_FILE, type SpecFile } from './apidesign';

const PATH = 'specs/pets.yaml';
const COLLECTION = '01HXSPEC0000000000PETSAPI0';
const LIST = '01HXSPEC00000000000LISTPET';
const CREATE = '01HXSPEC0000000000CREATEPT';
const GET = '01HXSPEC000000000000GETPET';

const PETS_V2 = `openapi: 3.0.3
info:
  title: Pets API
  version: 2.0.0
  description: Pets of the **demo** store.
servers:
  - url: https://pets.example.test/v2
tags:
  - name: pets
    description: Pet operations
paths:
  /pets:
    get:
      tags: [pets]
      operationId: listPets
      summary: List all pets
      parameters:
        - name: limit
          in: query
          required: true
          schema:
            type: integer
        - name: offset
          in: query
          schema:
            type: integer
      responses:
        '200':
          description: OK
          content:
            application/json:
              example: [{id: 1, name: Rex}]
  /pets/{id}:
    get:
      tags: [pets]
      operationId: getPet
      summary: Get pet
      parameters:
        - name: id
          in: path
          required: true
          schema:
            type: string
        - name: X-Api-Version
          in: header
          required: true
          schema:
            type: string
      responses:
        '200':
          description: OK
    delete:
      tags: [pets]
      operationId: deletePet
      summary: Delete pet
      parameters:
        - name: id
          in: path
          required: true
          schema:
            type: string
      responses:
        '204':
          description: Deleted
`;

const PETS: SpecFile = {
  entry: {
    path: PATH,
    name: 'pets.yaml',
    version: '3.0.3',
    errors: 0,
    warnings: 0,
    revision: 'r4',
    collections: [{ collection: COLLECTION, name: 'Pets API', stale: true }],
  },
  text: PETS_V2,
  lint: clean('3.0.3', 2, 3),
};

const PLAN: SyncPlan_Serialize = {
  id: '01HXSPEC00000000000000PLAN',
  spec: PATH,
  spec_revision: 'r4',
  collection: COLLECTION,
  collection_name: 'Pets API',
  added: [{ key: 'add:DELETE /pets/{id}', operation: 'DELETE /pets/{id}', name: 'Delete pet', folder: 'Pet ops' }],
  updated: [
    { key: `upd:${LIST}`, request: LIST, name: 'All pets', groups: ['params'] },
    { key: 'upd:collection', request: null, name: 'Pets API', groups: ['base_url'] },
  ],
  conflicts: [
    { key: `con:${LIST}:name`, request: LIST, name: 'All pets', group: 'name', ours: 'All pets', theirs: 'List all pets' },
    // The engine previews a header group as its canonical rows: key, value, enabled, description.
    {
      key: `con:${GET}:headers`,
      request: GET,
      name: 'Get pet',
      group: 'headers',
      ours: '[["X-Trace","1",true,""]]',
      theirs: '[["X-Api-Version","",true,""]]',
    },
  ],
  moved: [],
  orphaned: [{ key: `del:${CREATE}`, request: CREATE, name: 'Create pet', operation: 'POST /pets' }],
  unchanged: 0,
  relink: false,
  warnings: [],
};

export default {
  root: 'spec-sync-sheet',
  async setup(ctx) {
    await apiDesignWindow(ctx, [PETS, USERS_FILE], { spec_sync_preview: () => PLAN });
    (await shown('[data-testid="spec-sync-open"]:not(:disabled)'))?.click();
    await shown('[data-testid="spec-sync-conflicts"]');
  },
} satisfies FixtureScreenModule;
