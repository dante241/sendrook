// Locale-aware formatting through `Intl`, following the current UI language.

import { currentLang } from './index';

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB'];

/** `1536` → `1.5 KB` (en) / `1,5 KB` (vi); powers of 1024. */
export function formatSize(bytes: number): string {
  let value = bytes;
  let unit = 0;
  while (Math.abs(value) >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit++;
  }
  const n = new Intl.NumberFormat(currentLang(), { maximumFractionDigits: unit === 0 ? 0 : 1 }).format(value);
  return `${n} ${UNITS[unit]}`;
}

/** `120` → `120 ms`; a second or more → seconds. */
export function formatDuration(ms: number): string {
  const seconds = ms >= 1000;
  return new Intl.NumberFormat(currentLang(), {
    style: 'unit',
    unit: seconds ? 'second' : 'millisecond',
    unitDisplay: 'short',
    maximumFractionDigits: seconds ? 2 : 0,
  }).format(seconds ? ms / 1000 : ms);
}

/** Date and time of a unix timestamp in seconds. */
export function formatDate(unixSec: number): string {
  return new Intl.DateTimeFormat(currentLang(), { dateStyle: 'medium', timeStyle: 'short' }).format(
    new Date(unixSec * 1000),
  );
}

/** Plain number with the language's grouping and decimal marks. */
export function formatNumber(n: number): string {
  return new Intl.NumberFormat(currentLang()).format(n);
}
