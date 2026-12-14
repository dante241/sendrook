// Locale-aware formatting through `Intl`, following the current UI language.

import { currentLang } from './index';

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB'];

// Building an `Intl.NumberFormat` costs far more than formatting with one (a message log formats
// a size per visible row on every message): one per language and fraction digits.
const sizeFormats = new Map<string, Intl.NumberFormat>();
const secondFormats = new Map<string, Intl.NumberFormat>();

/** Empty cell glyph, not translated. */
export const NO_VALUE = '—';

/** `1536` → `1.5 KB` (en) / `1,5 KB` (vi); powers of 1024. */
export function formatSize(bytes: number): string {
  let value = bytes;
  let unit = 0;
  while (Math.abs(value) >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit++;
  }
  const lang = currentLang();
  const digits = unit === 0 ? 0 : 1;
  const key = `${lang} ${digits}`;
  let format = sizeFormats.get(key);
  if (!format) {
    format = new Intl.NumberFormat(lang, { maximumFractionDigits: digits });
    sizeFormats.set(key, format);
  }
  const n = format.format(value);
  return `${n} ${UNITS[unit]}`;
}

/**
 * `120` → `120 ms`; a second or more → `1.25 s` (en) / `1,25 s` (vi). The number follows the
 * language; the SI symbol does not (Intl would spell it out, e.g. `mili giây`).
 */
export function formatDuration(ms: number): string {
  const seconds = ms >= 1000;
  const n = new Intl.NumberFormat(currentLang(), { maximumFractionDigits: seconds ? 2 : 0 }).format(
    seconds ? ms / 1000 : ms,
  );
  return `${n} ${seconds ? 's' : 'ms'}`;
}

/** `2.25, 1` → `2.3 s` (en) / `2,3 s` (vi): always exactly `digits` fraction digits. */
export function formatSeconds(seconds: number, digits: number): string {
  const lang = currentLang();
  const key = `${lang} ${digits}`;
  let format = secondFormats.get(key);
  if (!format) {
    format = new Intl.NumberFormat(lang, { minimumFractionDigits: digits, maximumFractionDigits: digits });
    secondFormats.set(key, format);
  }
  return `${format.format(seconds)} s`;
}

/** Date and time of a unix timestamp in seconds. */
export function formatDate(unixSec: number): string {
  return new Intl.DateTimeFormat(currentLang(), { dateStyle: 'medium', timeStyle: 'short' }).format(
    new Date(unixSec * 1000),
  );
}

/** Day of a unix timestamp in seconds (no time), such as a certificate's expiry. */
export function formatDay(unixSec: number): string {
  return new Intl.DateTimeFormat(currentLang(), { dateStyle: 'medium' }).format(new Date(unixSec * 1000));
}

/** Plain number with the language's grouping and decimal marks. */
export function formatNumber(n: number): string {
  return new Intl.NumberFormat(currentLang()).format(n);
}
