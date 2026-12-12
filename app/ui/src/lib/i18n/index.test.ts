import { afterEach, describe, expect, it } from 'vitest';
import { setLang, tCode } from './index';

describe('engine args (strings) in messages', () => {
  afterEach(() => setLang('en'));

  it('a canonical integer string picks the plural variant', () => {
    setLang('en');
    expect(tCode('script.skipped_untrusted', { count: '1' })).toBe(
      '1 script was skipped because this workspace is not trusted',
    );
    expect(tCode('script.skipped_untrusted', { count: '5' })).toBe(
      '5 scripts were skipped because this workspace is not trusted',
    );
  });

  it('leading zeros, signs, decimals and long ids stay as written', () => {
    setLang('en');
    for (const limit of ['007', '-3', '1.5', '12345678901234'])
      expect(tCode('script.logs_truncated', { location: 'Post JSON', limit })).toBe(
        `Console output of the script in Post JSON was cut after ${limit} lines`,
      );
  });

  it('a large integer renders its digits without grouping', () => {
    for (const lang of ['en', 'vi']) {
      setLang(lang);
      expect(tCode('script.logs_truncated', { location: 'x', limit: '12345' })).toContain('12345');
    }
  });
});
