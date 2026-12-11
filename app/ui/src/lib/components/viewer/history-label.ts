// When a stored send happened, in the words every history surface uses: the list's day headings and
// row times, the History view's subtitle and the comparison choices ("Today 22:51 · 401"). Today and
// Yesterday count from `now` in local time; other days show the date, with the year only when it
// differs. `clock` picks the 24-hour clock ('h23', the list and the view) or the locale's ('locale').

import type { HistorySummary_Serialize } from '../../bindings';
import { currentLang, t } from '../../i18n';

export type HistoryClock = 'h23' | 'locale';

const DAY_MS = 86_400_000;

function startOfDay(ms: number): number {
  const d = new Date(ms);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/** Whole days from the day of `at` to the day of `now`. */
function daysAgo(at: number, now: number): number {
  return Math.round((startOfDay(now) - startOfDay(at)) / DAY_MS);
}

/** The time of `at` on `clock`, in the UI language. */
export function historyTime(at: number, clock: HistoryClock): string {
  const options: Intl.DateTimeFormatOptions =
    clock === 'h23' ? { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' } : { timeStyle: 'short' };
  return new Intl.DateTimeFormat(currentLang(), options).format(at);
}

/** The day of `at` seen from `now`: Today, Yesterday, else the date (the year only for another year). */
export function historyDay(at: number, now: number): string {
  const ago = daysAgo(at, now);
  if (ago === 0) return t('history-today');
  if (ago === 1) return t('history-yesterday');
  const sameYear = new Date(at).getFullYear() === new Date(now).getFullYear();
  return new Intl.DateTimeFormat(currentLang(), { day: 'numeric', month: 'short', year: sameYear ? undefined : 'numeric' }).format(at);
}

/** The day and time of `at` seen from `now` on `clock`: "Today 23:04", "Yesterday 17:12", "1 Mar 21:05". */
export function historyWhen(at: number, now: number, clock: HistoryClock): string {
  const time = historyTime(at, clock);
  const ago = daysAgo(at, now);
  if (ago === 0) return t('viewer-history-today', { time });
  if (ago === 1) return t('viewer-history-yesterday', { time });
  return t('history-day-time', { day: historyDay(at, now), time });
}

/** `when · status` of `entry`; a failed send shows its error code instead of a status. */
export function historyLabel(entry: HistorySummary_Serialize, now = Date.now()): string {
  return t('viewer-history-choice', {
    when: historyWhen(entry.started_unix_ms, now, 'locale'),
    status: String(entry.status ?? entry.error_code ?? ''),
  });
}
