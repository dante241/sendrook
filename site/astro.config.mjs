// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import { pluginFramesTexts } from '@astrojs/starlight/expressive-code';

// Starlight ships no Vietnamese strings for the code copy button.
pluginFramesTexts.addLocale('vi', {
  terminalWindowFallbackTitle: 'Cửa sổ terminal',
  copyButtonTooltip: 'Sao chép',
  copyButtonCopied: 'Đã sao chép!',
});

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
      logo: { src: './src/assets/logo.svg' },
      // The header carries the marketing nav (Download, Docs, GitHub) in place of the social icons.
      components: { SocialIcons: './src/components/starlight/HeaderNav.astro' },
      // Code blocks match the marketing <pre>: one frame style (no empty terminal title bar), the
      // site's hairline, radius and raised surface; the theme keeps the syntax colours.
      expressiveCode: {
        defaultProps: { frame: 'code' },
        styleOverrides: {
          borderColor: 'var(--sep)',
          borderRadius: 'var(--r-lg)',
          codeBackground: 'var(--bg-2)',
          codePaddingBlock: 'var(--s4)',
          codePaddingInline: 'var(--s4)',
          codeLineHeight: '1.5',
        },
      },
      favicon: '/favicon.svg',
      customCss: ['./src/styles/tokens.css', './src/styles/starlight.css'],
      routeMiddleware: './src/routeData.ts',
      sidebar: [{ label: 'Docs', translations: { vi: 'Tài liệu' }, items: [{ autogenerate: { directory: 'docs' } }] }],
    }),
  ],
});
