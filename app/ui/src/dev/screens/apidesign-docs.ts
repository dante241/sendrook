// The Docs Preview of `specs/pets.yaml` (the `PETS_V1` spec, no problems): the engine's `SpecDoc`
// of that text with its title, servers and the three operations of tag `pets`.
import type { DocOperation_Serialize, SpecDoc_Serialize } from '../../lib/bindings';
import { view } from '../../lib/stores/apidesign';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';
import { apiDesignWindow, clean, USERS_FILE, type SpecFile } from './apidesign';

const PETS_V1 = `openapi: 3.0.3
info:
  title: Pets API
  version: 1.0.0
  description: Pets of the **demo** store.
servers:
  - url: https://pets.example.test/v1
tags:
  - name: pets
    description: Pet operations
paths:
  /pets:
    get:
      tags: [pets]
      operationId: listPets
      summary: List pets
      parameters:
        - name: limit
          in: query
          schema:
            type: integer
      responses:
        '200':
          description: OK
          content:
            application/json:
              example: [{id: 1, name: Rex}]
    post:
      tags: [pets]
      operationId: createPet
      summary: Create pet
      requestBody:
        content:
          application/json:
            example: {name: Rex}
      responses:
        '201':
          description: Created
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
      responses:
        '200':
          description: OK
`;

type OpFields = Pick<DocOperation_Serialize, 'key' | 'summary' | 'operation_id' | 'line'>;
const op = (fields: OpFields & Partial<DocOperation_Serialize>): DocOperation_Serialize => {
  const [method, path] = fields.key.split(' ');
  return { method: method!, path: path!, description: '', deprecated: false, params: [], body: null, responses: [], ...fields };
};

/** `spec_doc` of `PETS_V1`. */
const PETS_DOC: SpecDoc_Serialize = {
  title: 'Pets API',
  version: '1.0.0',
  description: 'Pets of the **demo** store.',
  servers: [{ url: 'https://pets.example.test/v1', description: '' }],
  tags: [
    {
      name: 'pets',
      description: 'Pet operations',
      operations: [
        op({
          key: 'GET /pets',
          summary: 'List pets',
          operation_id: 'listPets',
          line: 13,
          params: [{ name: 'limit', location: 'query', required: false, schema: 'integer', description: '' }],
          responses: [{ status: '200', description: 'OK', media: 'application/json', example: '[\n  {\n    "id": 1,\n    "name": "Rex"\n  }\n]' }],
        }),
        op({
          key: 'POST /pets',
          summary: 'Create pet',
          operation_id: 'createPet',
          line: 28,
          body: { media: 'application/json', example: '{\n  "name": "Rex"\n}' },
          responses: [{ status: '201', description: 'Created', media: '', example: '' }],
        }),
        op({
          key: 'GET /pets/{id}',
          summary: 'Get pet',
          operation_id: 'getPet',
          line: 40,
          params: [{ name: 'id', location: 'path', required: true, schema: 'string', description: '' }],
          responses: [{ status: '200', description: 'OK', media: '', example: '' }],
        }),
      ],
    },
  ],
};

const PETS: SpecFile = {
  entry: { path: 'specs/pets.yaml', name: 'pets.yaml', version: '3.0.3', errors: 0, warnings: 0, revision: 'r3', collections: [] },
  text: PETS_V1,
  lint: clean('3.0.3', 2, 3),
};

export default {
  root: 'spec-docs',
  async setup(ctx) {
    await apiDesignWindow(ctx, [PETS, USERS_FILE], { spec_doc: () => PETS_DOC });
    view.set('docs');
    await shown('[data-testid="spec-doc-op"]');
  },
} satisfies FixtureScreenModule;
