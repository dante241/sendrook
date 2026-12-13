import { svelte } from '@sveltejs/vite-plugin-svelte';
import { svelteTesting } from '@testing-library/svelte/vite';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [svelte(), svelteTesting()],
  clearScreen: false,
  resolve: { conditions: ['browser'] },
  server: {
    port: 5173,
    strictPort: true,
    fs: { allow: ['.', '../../locales'] },
  },
  build: { target: 'es2022' },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.ts'],
    setupFiles: ['./src/test/setup.ts'],
    // Node would load graphql-language-service's CommonJS build, which brings a second copy of `graphql`
    // next to the ES module one the app imports; process it as ESM so tests share one copy, as the bundle does.
    server: { deps: { inline: ['cm6-graphql', 'graphql-language-service'] } },
    alias: [{ find: /^graphql-language-service$/, replacement: 'graphql-language-service/esm/index.js' }],
  },
});
