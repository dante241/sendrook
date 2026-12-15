import type { EnvironmentSnapshot, VarLayer, Variable, VariableContext, VariableInfo } from '../../bindings';

/**
 * The `{{` suggestion context of an environment's variables outside a request: environment `envId`
 * (none: only the globals) over the globals, enabled rows only; a name in both is the environment's,
 * as the engine resolves it. Secret and prompt values are never carried (`null`), as in the engine's context.
 */
export function envContext(snapshot: EnvironmentSnapshot | null, envId: string | null): VariableContext {
  const environment = envId ? snapshot?.environments.find((e) => e.id === envId) : undefined;
  const seen = new Set<string>();
  const variables: VariableInfo[] = [];
  const add = (rows: Variable[] | undefined, layer: VarLayer) => {
    for (const v of rows ?? []) {
      if (v.enabled === false || seen.has(v.key)) continue;
      seen.add(v.key);
      const secret = v.secret ?? false;
      const prompt = v.prompt ?? false;
      variables.push({ name: v.key, layer, value: secret || prompt ? null : v.value, prompt, secret });
    }
  };
  add(environment?.variables, 'environment');
  add(snapshot?.globals, 'global');
  return { request_id: '', revision: 0, variables, requests: [], issues: [] };
}
