// Formatting of the realtime message log.

/** Height of a log row in px; the same as the `--row-h-log` token. */
export const MESSAGE_ROW_HEIGHT = 28;

/** `HH:MM:SS.mmm` local time of a message stamped in unix microseconds, in `lang`. */
export function formatTime(atUnixUs: number, lang: string): string {
  return new Intl.DateTimeFormat(lang, {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    fractionalSecondDigits: 3,
    hourCycle: 'h23',
  }).format(new Date(atUnixUs / 1000));
}

/** A message body as shown in the detail: JSON pretty-printed, anything else as is. */
export function prettyBody(data: string): string {
  try {
    return JSON.stringify(JSON.parse(data), null, 2);
  } catch {
    return data;
  }
}
