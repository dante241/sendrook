// Formatting of the realtime message log.

/** Height of a log row in px; the same as the `--row-h-log` token. */
export const MESSAGE_ROW_HEIGHT = 28;

// Building an `Intl.DateTimeFormat` costs far more than formatting with one, and a busy log
// re-renders its visible rows on every message: one formatter per language.
const timeFormats = new Map<string, Intl.DateTimeFormat>();

/** `HH:MM:SS.mmm` local time of a message stamped in unix microseconds, in `lang`. */
export function formatTime(atUnixUs: number, lang: string): string {
  let format = timeFormats.get(lang);
  if (!format) {
    format = new Intl.DateTimeFormat(lang, {
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
      fractionalSecondDigits: 3,
      hourCycle: 'h23',
    });
    timeFormats.set(lang, format);
  }
  return format.format(new Date(atUnixUs / 1000));
}

/** A message body as shown in the detail: JSON pretty-printed, anything else as is. */
export function prettyBody(data: string): string {
  try {
    return JSON.stringify(JSON.parse(data), null, 2);
  } catch {
    return data;
  }
}
