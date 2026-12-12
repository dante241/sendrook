// How an HTTP method is drawn: its colour class (a `--m-*` token) and its badge label. One rule
// everywhere a method is a badge (sidebar rows, request tabs, the URL bar picker, history, palette,
// docs): at most five monospace characters, so DELETE reads DEL and OPTIONS reads OPT, with the full
// name in the tooltip. Only the picker's list, where the verb is chosen, spells each one out.

/** The standard methods, in the order the picker lists them. */
export const METHODS = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'] as const;

const KNOWN: Record<string, readonly [cls: string, short: string]> = {
  GET: ['m-get', 'GET'],
  POST: ['m-post', 'POST'],
  PUT: ['m-put', 'PUT'],
  PATCH: ['m-patch', 'PATCH'],
  DELETE: ['m-del', 'DEL'],
  HEAD: ['m-head', 'HEAD'],
  OPTIONS: ['m-options', 'OPT'],
};

/** Colour class and badge label of `method`; any other method is grey and keeps its own name. */
export function methodLook(method: string): { cls: string; short: string } {
  const [cls, short] = KNOWN[method.toUpperCase()] ?? ['m-other', method];
  return { cls, short };
}
