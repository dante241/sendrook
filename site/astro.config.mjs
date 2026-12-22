// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

export default defineConfig({
  site: 'https://sendrook.dev',
  outDir: process.env.SITE_DIST || './dist',
  cacheDir: process.env.SITE_DIST ? process.env.SITE_DIST + '-cache' : './node_modules/.astro',
  integrations: [
    starlight({
      title: 'Sendrook',
      defaultLocale: 'root',
      locales: {
        root: { label: 'English', lang: 'en' },
        vi: { label: 'Tiếng Việt', lang: 'vi' },
      },
      social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/dante241/sendrook' }],
      logo: { src: './src/assets/logo.svg' },
      favicon: '/favicon.svg',
      customCss: ['./src/styles/tokens.css', './src/styles/starlight.css'],
      routeMiddleware: './src/routeData.ts',
      sidebar: [{ label: 'Docs', translations: { vi: 'Tài liệu' }, items: [{ autogenerate: { directory: 'docs' } }] }],
    }),
  ],
});
