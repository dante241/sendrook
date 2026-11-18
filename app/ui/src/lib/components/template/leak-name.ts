// Suggested variable name for the quick fix of a `secret.plaintext` issue (D24).

import type { TemplateIssue } from '../../bindings';

/** `X-Api-Key` → `x_api_key`, `apiKey` → `api_key`; letters and digits only, joined by `_`. */
function snakeCase(s: string): string {
  return s
    .replace(/([a-z0-9])([A-Z])/g, '$1_$2')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '_')
    .replace(/^_+|_+$/g, '');
}

/**
 * Header or query param `fieldKey` → `<snake_case key>_token`; an auth field → its name (`password`);
 * anything else (body, URL, …) → the detected kind (`aws_access_key`).
 */
export function suggestSecretName(issue: TemplateIssue, fieldKey: string | null): string {
  const kind = snakeCase(String(issue.diagnostic.args?.kind ?? '')) || 'secret';
  const field = issue.field;
  if (field.type === 'auth') return snakeCase(field.key) || kind;
  if ((field.type === 'header' || field.type === 'param') && fieldKey) {
    const key = snakeCase(fieldKey);
    if (key) return `${key}_token`;
  }
  return kind;
}
