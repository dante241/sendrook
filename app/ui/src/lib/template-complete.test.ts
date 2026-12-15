// Template suggestions after `{{`: plugin template functions join the built-in dynamic values.
import { describe, expect, it } from 'vitest';
import type { VariableContext } from './bindings';
import { filterSuggestions, templateSuggestions } from './template-complete';

const ctx = (functions?: string[]): VariableContext => ({ variables: [], requests: [], ...(functions ? { functions } : {}) }) as unknown as VariableContext;

const labels = (before: string, after: string, c: VariableContext | null) => {
  const s = templateSuggestions(before, after, c);
  if (!s) throw new Error('no suggestions');
  return s.options;
};

describe('plugin function suggestions', () => {
  it('offers each function as `$<name>`, closed unless `}}` follows', () => {
    const options = labels('{{$f', '', ctx(['faker.email', 'faker.name']));
    expect(filterSuggestions(options, '$f').map((o) => o.label)).toEqual(['$faker.email', '$faker.name']);
    expect(options.find((o) => o.label === '$faker.name')).toMatchObject({ apply: '$faker.name}}', type: 'function' });
    expect(labels('{{$f', '}}', ctx(['faker.name'])).find((o) => o.label === '$faker.name')?.apply).toBe('$faker.name');
  });

  it('offers no plugin function when the context lists none', () => {
    for (const c of [ctx(), null]) {
      expect(labels('{{', '', c).filter((o) => o.label.includes('.') && o.label.startsWith('$'))).toEqual([]);
    }
  });
});
