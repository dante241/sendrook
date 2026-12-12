// Responsive check only (no artboard): the ScriptsTests screen with a fourth, failing test whose long chai
// reason must end in an ellipsis inside the Test column, never cut mid-word.
import scriptsTests from './scripts-tests';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'scripts-panel',
  async setup(ctx) {
    ctx.data.response = {
      ...ctx.data.response,
      tests: [
        ...(ctx.data.response.tests ?? []),
        {
          name: 'responds with the created user and its id',
          passed: false,
          error:
            'expected response to have status code 201 but got 200, and expected { name: "Sendrook" } to have property "id"',
          source: 'script',
          owner: 'Post JSON',
          elapsed_us: 1200,
        },
      ],
    };
    await scriptsTests.setup(ctx);
  },
} satisfies FixtureScreenModule;
