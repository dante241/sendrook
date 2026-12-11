// The short name of a stored send in comparison choices: "Today 22:51 · 401".

import type { HistorySummary_Serialize } from '../../bindings';
import { currentLang, t } from '../../i18n';

const DAY_MS = 86_400_000;

function startOfDay(ms: number): number {
  const d = new Date(ms);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

/** When `entry` was sent, relative to `now` for today and yesterday, in the UI language. */
export function historyWhen(entry: HistorySummary_Serialize, now = Date.now()): string {
  const lang = currentLang();
  const at = new Date(entry.started_unix_ms);
  const time = new Intl.DateTimeFormat(lang, { timeStyle: 'short' }).format(at);
  const days = Math.round((startOfDay(now) - startOfDay(entry.started_unix_ms)) / DAY_MS);
  if (days === 0) return t('viewer-history-today', { time });
  if (days === 1) return t('viewer-history-yesterday', { time });
  return new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(at);
}

/** `when · status` of `entry`; a failed send shows its error code instead of a status. */
export function historyLabel(entry: HistorySummary_Serialize, now = Date.now()): string {
  return t('viewer-history-choice', { when: historyWhen(entry, now), status: String(entry.status ?? entry.error_code ?? '') });
}
