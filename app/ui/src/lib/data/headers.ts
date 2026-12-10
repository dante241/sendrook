// Suggestions for the header table: common request header names and the usual values of a few of them.

export const HEADER_NAMES: readonly string[] = [
  'Accept',
  'Accept-Encoding',
  'Accept-Language',
  'Access-Control-Request-Method',
  'Authorization',
  'Cache-Control',
  'Connection',
  'Content-Disposition',
  'Content-Encoding',
  'Content-Language',
  'Content-Length',
  'Content-Type',
  'Cookie',
  'DNT',
  'Expect',
  'Forwarded',
  'From',
  'Host',
  'If-Match',
  'If-Modified-Since',
  'If-None-Match',
  'If-Range',
  'If-Unmodified-Since',
  'Origin',
  'Pragma',
  'Prefer',
  'Proxy-Authorization',
  'Range',
  'Referer',
  'TE',
  'Upgrade',
  'User-Agent',
  'Via',
  'X-API-Key',
  'X-Correlation-ID',
  'X-Forwarded-For',
  'X-Forwarded-Host',
  'X-Forwarded-Proto',
  'X-Request-ID',
  'X-Requested-With',
];

export const MIME_TYPES: readonly string[] = [
  'application/json',
  'application/xml',
  'application/x-www-form-urlencoded',
  'multipart/form-data',
  'text/plain',
  'text/html',
  'text/xml',
  'text/csv',
  'application/javascript',
  'application/octet-stream',
  'application/pdf',
  'application/graphql',
  'application/ld+json',
  'application/problem+json',
  'application/vnd.api+json',
  'application/x-ndjson',
  'image/png',
  'image/jpeg',
  'image/webp',
  'image/svg+xml',
  '*/*',
];

const VALUES: Record<string, readonly string[]> = {
  accept: MIME_TYPES,
  'content-type': MIME_TYPES,
  'accept-encoding': ['gzip, deflate, br', 'gzip', 'deflate', 'br', 'identity'],
  'cache-control': ['no-cache', 'no-store', 'max-age=0', 'must-revalidate'],
  connection: ['keep-alive', 'close'],
  authorization: ['Bearer ', 'Basic '],
  prefer: ['return=representation', 'return=minimal'],
};

/** A typical value of a few headers, shown beside the name in the suggestions. */
const HINTS: Record<string, () => string> = {
  accept: () => '*/*',
  'accept-encoding': () => 'gzip, br',
  'accept-language': () => [...new Set([navigator.language, navigator.language.split('-')[0]])].join(', '),
  'cache-control': () => 'no-cache',
  connection: () => 'keep-alive',
  'content-type': () => 'application/json',
};

/** Typical value of header `name` (case-insensitive), if it has one. */
export function headerHint(name: string): string | undefined {
  return HINTS[name.trim().toLowerCase()]?.();
}

/** Usual values of header `name` (case-insensitive); empty when there are none. */
export function headerValues(name: string): readonly string[] {
  return VALUES[name.trim().toLowerCase()] ?? [];
}

/** `options` matching `query` (case-insensitive): prefix matches first, then other matches. */
export function matching(options: readonly string[], query: string, limit = 8): string[] {
  const q = query.trim().toLowerCase();
  const starts = options.filter((o) => o.toLowerCase().startsWith(q));
  const contains = q ? options.filter((o) => !o.toLowerCase().startsWith(q) && o.toLowerCase().includes(q)) : [];
  return [...starts, ...contains].filter((o) => o.toLowerCase() !== q).slice(0, limit);
}
