// When a stored send happened, as every history surface says it: the list's day headings, the History
// view's subtitle (24-hour clock) and the comparison choices (the locale's clock). Today and Yesterday
// count from `now` in local time; other days show the date, with the year only when it differs.

import { afterEach, describe, expect, it } from 'vitest';
import { setLang } from '../../i18n';
import { historyDay, historyWhen } from '../viewer/history-label';

const local = (y: number, m: number, d: number, h = 0, min = 0) => new Date(y, m - 1, d, h, min).getTime();
const NOW = local(2026, 3, 12, 22, 0);
const TODAY = local(2026, 3, 12, 21, 5);
const YESTERDAY = local(2026, 3, 11, 8, 3);
const EARLIER = local(2026, 3, 1, 21, 5);
const LAST_YEAR = local(2025, 12, 30, 7, 9);

const h23 = (lang: string, at: number) => new Intl.DateTimeFormat(lang, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(at);
const short = (lang: string, at: number) => new Intl.DateTimeFormat(lang, { timeStyle: 'short' }).format(at);
const day = (lang: string, at: number, year = false) =>
  new Intl.DateTimeFormat(lang, { day: 'numeric', month: 'short', year: year ? 'numeric' : undefined }).format(at);

afterEach(() => setLang('en'));

describe('history time labels', () => {
  it('day headings: Today, Yesterday, then the date with the year only for another year', () => {
    expect(historyDay(TODAY, NOW)).toBe('Today');
    expect(historyDay(YESTERDAY, NOW)).toBe('Yesterday');
    expect(historyDay(EARLIER, NOW)).toBe(day('en', EARLIER));
    expect(historyDay(LAST_YEAR, NOW)).toBe(day('en', LAST_YEAR, true));
  });

  it('on the 24-hour clock: Today 21:05, Yesterday 08:03, the date and time otherwise', () => {
    expect(historyWhen(TODAY, NOW, 'h23')).toBe('Today 21:05');
    expect(historyWhen(YESTERDAY, NOW, 'h23')).toBe('Yesterday 08:03');
    expect(historyWhen(EARLIER, NOW, 'h23')).toBe(`${day('en', EARLIER)} ${h23('en', EARLIER)}`);
    expect(historyWhen(LAST_YEAR, NOW, 'h23')).toBe(`${day('en', LAST_YEAR, true)} ${h23('en', LAST_YEAR)}`);
  });

  it("on the locale's clock: the time as the locale writes it", () => {
    expect(historyWhen(TODAY, NOW, 'locale')).toBe(`Today ${short('en', TODAY)}`);
    expect(historyWhen(YESTERDAY, NOW, 'locale')).toBe(`Yesterday ${short('en', YESTERDAY)}`);
    const earlier = historyWhen(EARLIER, NOW, 'locale');
    expect(earlier).toContain(historyDay(EARLIER, NOW));
    expect(earlier).toContain(short('en', EARLIER));
  });

  it('follows the UI language', () => {
    setLang('vi');
    expect(historyDay(TODAY, NOW)).toBe('Hôm nay');
    expect(historyDay(YESTERDAY, NOW)).toBe('Hôm qua');
    expect(historyWhen(TODAY, NOW, 'h23')).toBe('Hôm nay 21:05');
    expect(historyWhen(YESTERDAY, NOW, 'h23')).toBe('Hôm qua 08:03');
    expect(historyWhen(EARLIER, NOW, 'h23')).toBe(`${day('vi', EARLIER)} ${h23('vi', EARLIER)}`);
  });
});
