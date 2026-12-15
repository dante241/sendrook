// What the auth editor shows for each auth kind: its fields (named like the model, snake_case), how
// each is edited, when it applies, and the minimal model a newly chosen kind starts from.

import type { Auth, PluginAuthTypeInfo, PluginCatalog } from '../../bindings';
import { t } from '../../i18n';

export type AuthType = Auth['type'];

/** The built-in kinds; auth types of enabled plugins follow them in the Type menu. */
export const AUTH_TYPES: readonly AuthType[] = ['inherit', 'none', 'basic', 'bearer', 'api_key', 'digest', 'oauth2', 'oauth1', 'aws_sigv4', 'jwt'];

/** The disabled line between the built-in kinds and the plugin ones. */
export const PLUGIN_SEPARATOR = { value: 'plugin:-', label: '──────', disabled: true } as const;

/** The Type menu value of a plugin's auth type. */
export function pluginTypeValue(plugin: string, authType: string): string {
  return `plugin:${plugin}:${authType}`;
}

/** The auth type of `catalog` (enabled plugins only) that `plugin` provides as `authType`. */
export function pluginAuthType(catalog: PluginCatalog | null, plugin: string, authType: string): PluginAuthTypeInfo | undefined {
  return catalog?.auth_types.find((a) => a.plugin === plugin && a.auth_type === authType);
}

/**
 * Why a plugin auth cannot be used here: `missing` when the plugin is not installed, `disabled` when it
 * is installed but not enabled; `null` when it can be used or when that is not known (no catalog yet,
 * or the enabled plugin lacks the auth type).
 */
export function pluginAuthState(catalog: PluginCatalog | null, plugin: string, authType: string): 'missing' | 'disabled' | null {
  if (!catalog || pluginAuthType(catalog, plugin, authType)) return null;
  const info = catalog.plugins.find((p) => p.installed.id === plugin);
  if (!info) return 'missing';
  return info.installed.status === 'enabled' ? null : 'disabled';
}

type Model = Record<string, unknown>;

export interface FieldDef {
  key: string;
  /** `secret`: masked input; `area`: multi-line text; `select`: one of `options`; `check`: a boolean. */
  control: 'text' | 'secret' | 'area' | 'select' | 'check';
  /** Option values; labels come from `auth-option-<value>` unless `raw`. */
  options?: readonly string[];
  /** Options shown as written (algorithm names), not translated. */
  raw?: boolean;
  /** Left out of the model when empty (absent = default). */
  optional?: boolean;
  /** Whether the field applies to the current model. */
  when?: (auth: Model) => boolean;
  /** Shown under Token options, closed by default. */
  advanced?: boolean;
}

const PLACEMENT = ['header', 'query'] as const;
const hmac = (a: Model) => String(a.algorithm ?? '').startsWith('HS');
const grant = (...grants: string[]) => (a: Model) => grants.includes(String(a.grant));

/** The OAuth 2.0 grant choice that is the authorization code grant with PKCE (`pkce` on). */
export const GRANT_PKCE = 'authorization_code_pkce';

/** A select's value: the OAuth 2.0 grant folds PKCE in, as one choice. */
export function fieldValue(type: AuthType, key: string, model: Model): string {
  if (type === 'oauth2' && key === 'grant' && model.grant === 'authorization_code' && model.pkce === true) return GRANT_PKCE;
  const v = model[key];
  return typeof v === 'string' ? v : '';
}

/** The model fields a select choice sets. */
export function fieldPatch(type: AuthType, key: string, value: string): Model {
  if (type !== 'oauth2' || key !== 'grant') return { [key]: value };
  if (value === GRANT_PKCE) return { grant: 'authorization_code', pkce: true };
  return value === 'authorization_code' ? { grant: value, pkce: false } : { grant: value };
}

export const FIELDS: Partial<Record<AuthType, readonly FieldDef[]>> = {
  basic: [
    { key: 'username', control: 'text' },
    { key: 'password', control: 'secret' },
  ],
  bearer: [
    { key: 'token', control: 'secret' },
    { key: 'prefix', control: 'text', optional: true },
  ],
  api_key: [
    { key: 'key', control: 'text' },
    { key: 'value', control: 'secret' },
    { key: 'add_to', control: 'select', options: PLACEMENT },
  ],
  digest: [
    { key: 'username', control: 'text' },
    { key: 'password', control: 'secret' },
    { key: 'algorithm', control: 'select', options: ['', 'md5', 'md5_sess', 'sha256', 'sha256_sess'], raw: true, optional: true },
    { key: 'qop', control: 'text', optional: true },
  ],
  oauth2: [
    { key: 'grant', control: 'select', options: [GRANT_PKCE, 'authorization_code', 'client_credentials', 'device_code', 'password'] },
    { key: 'auth_url', control: 'text', optional: true, when: grant('authorization_code') },
    { key: 'device_url', control: 'text', optional: true, when: grant('device_code') },
    { key: 'token_url', control: 'text' },
    { key: 'client_id', control: 'text' },
    { key: 'client_secret', control: 'secret', optional: true },
    { key: 'username', control: 'text', optional: true, when: grant('password') },
    { key: 'password', control: 'secret', optional: true, when: grant('password') },
    { key: 'scope', control: 'text', optional: true },
    { key: 'audience', control: 'text', optional: true, advanced: true },
    { key: 'resource', control: 'text', optional: true, advanced: true },
    { key: 'callback_url', control: 'text', optional: true, when: grant('authorization_code'), advanced: true },
    { key: 'client_auth', control: 'select', options: ['basic', 'body'], advanced: true },
    { key: 'add_to', control: 'select', options: PLACEMENT, advanced: true },
    { key: 'token_prefix', control: 'text', optional: true, advanced: true },
    { key: 'auto_refresh', control: 'check', advanced: true },
    { key: 'extra_params', control: 'text', optional: true, advanced: true },
  ],
  aws_sigv4: [
    { key: 'access_key', control: 'text' },
    { key: 'secret_key', control: 'secret' },
    { key: 'session_token', control: 'secret', optional: true },
    { key: 'region', control: 'text' },
    { key: 'service', control: 'text' },
    { key: 'add_to', control: 'select', options: PLACEMENT },
  ],
  jwt: [
    { key: 'algorithm', control: 'select', options: ['HS256', 'HS384', 'HS512', 'RS256', 'RS384', 'RS512', 'ES256', 'ES384'], raw: true },
    { key: 'secret', control: 'secret', optional: true, when: hmac },
    { key: 'secret_base64', control: 'check', when: hmac },
    { key: 'private_key', control: 'area', optional: true, when: (a) => !hmac(a) },
    { key: 'key_path', control: 'text', optional: true, when: (a) => !hmac(a) },
    { key: 'header_json', control: 'area', optional: true },
    { key: 'payload_json', control: 'area' },
    { key: 'add_to', control: 'select', options: PLACEMENT },
    { key: 'prefix', control: 'text', optional: true, when: (a) => a.add_to !== 'query' },
    { key: 'query_key', control: 'text', optional: true, when: (a) => a.add_to === 'query' },
  ],
  oauth1: [
    { key: 'signature_method', control: 'select', options: ['HMAC-SHA1', 'PLAINTEXT'], raw: true },
    { key: 'consumer_key', control: 'text' },
    { key: 'consumer_secret', control: 'secret', optional: true },
    { key: 'token', control: 'text', optional: true },
    { key: 'token_secret', control: 'secret', optional: true },
    { key: 'callback', control: 'text', optional: true },
    { key: 'verifier', control: 'text', optional: true },
    { key: 'realm', control: 'text', optional: true },
    { key: 'add_to', control: 'select', options: ['header', 'query', 'body'] },
    { key: 'include_body_hash', control: 'check' },
  ],
};

/** The required fields a newly chosen kind starts with. */
const STARTS: Record<AuthType, Model> = {
  inherit: {},
  none: {},
  basic: { username: '', password: '' },
  bearer: { token: '' },
  api_key: { key: '', value: '', add_to: 'header' },
  digest: { username: '', password: '' },
  oauth2: { grant: 'client_credentials', token_url: '', client_id: '', pkce: true, client_auth: 'basic', add_to: 'header', auto_refresh: true },
  aws_sigv4: { access_key: '', secret_key: '', region: '', service: '', add_to: 'header' },
  jwt: { algorithm: 'HS256', payload_json: '{}', add_to: 'header' },
  oauth1: { signature_method: 'HMAC-SHA1', consumer_key: '', add_to: 'header' },
  plugin: { plugin: '', auth_type: '', fields: {} },
};

export function startAuth(type: AuthType): Auth {
  return { type, ...STARTS[type] } as Auth;
}

/** Fluent key part for a model name (`api_key` → `api-key`). */
export function slug(name: string): string {
  return name.replaceAll('_', '-').toLowerCase();
}

/** Translated name of an auth kind ("Basic Auth"). */
export function authTypeLabel(type: string): string {
  return t(`auth-type-${slug(type)}`);
}
