/** Colour of an example's saved HTTP status: 2xx ok, 3xx warn, 4xx/5xx err. */
export function statusTone(status: number): 'ok' | 'warn' | 'err' {
  return status >= 400 ? 'err' : status >= 300 ? 'warn' : 'ok';
}
