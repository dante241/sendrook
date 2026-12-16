// The Assistant screen with a reply whose checks take every verdict the card draws: a passing status check, a
// failing email check and a response time check the dry run does not evaluate, under the warning that the
// reply was cut at the size limit.
import { assistantChecksResult } from '../fixture-data';
import type { FixtureScreenModule } from '../fixture';
import { assistantAnswered } from './assistant';

export default {
  root: 'assistant-artifact',
  setup: (ctx) => assistantAnswered(ctx, assistantChecksResult()),
} satisfies FixtureScreenModule;
