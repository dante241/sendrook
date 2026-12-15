import { describe, expect, it } from 'vitest';
import { requestLabel } from './request-label';

const req = (name: string, url: string | null) => ({ kind: 'Request' as const, name, url });

describe('requestLabel', () => {
  it('shows the URL path and query of a request still named like a new one, in any language and kind', () => {
    expect(requestLabel(req('New request', '{{URI}}/verifyOTP'))).toBe('/verifyOTP');
    expect(requestLabel(req('New request', 'https://x.io/b?q=1#top'))).toBe('/b?q=1');
    expect(requestLabel(req('Request mới', 'localhost:3000/users/{{id}}'))).toBe('/users/{{id}}');
    expect(requestLabel(req('New GraphQL Request', 'https://api.x/graphql'))).toBe('/graphql');
    expect(requestLabel(req('New request', '/health'))).toBe('/health');
  });

  it('keeps the name when renamed, or when the URL has no path', () => {
    expect(requestLabel(req('Login', '{{base}}/login'))).toBe('Login');
    for (const url of ['', 'https://x.io', 'https://x.io/', '{{base}}', '{{base}}/', null]) {
      expect(requestLabel(req('New request', url)), String(url)).toBe('New request');
    }
    expect(requestLabel({ kind: 'Folder', name: 'New request', url: '/a' })).toBe('New request');
  });
});
