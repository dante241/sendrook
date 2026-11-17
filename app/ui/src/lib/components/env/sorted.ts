import type { Environment } from '../../bindings';

/** `environments` ordered by name for `language` (user-typed names, compared as the user reads them). */
export function sortedEnvironments<T extends Pick<Environment, 'name'>>(environments: readonly T[], language: string): T[] {
  const collator = new Intl.Collator(language);
  return [...environments].sort((a, b) => collator.compare(a.name, b.name));
}
