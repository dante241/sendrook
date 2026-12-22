export type Lang = 'en' | 'vi';

export const langs: readonly Lang[] = ['en', 'vi'];

export const ui: Record<Lang, Record<string, string>> = {
  en: {
    'nav.label': 'Main',
    'nav.home': 'Sendrook home',
    'nav.download': 'Download',
    'nav.docs': 'Docs',
    'nav.github': 'GitHub',
    'lang.switch': 'Tiếng Việt',
    'lang.switchLabel': 'Đọc trang này bằng tiếng Việt',
    'skip': 'Skip to content',
    'footer.license': 'MIT OR Apache-2.0',
    'footer.source': 'Source on GitHub',
    'footer.tagline': 'An open-source API client for your desktop.',
    'footer.label': 'Site',
    'footer.product': 'Product',
    'footer.project': 'Project',
    'footer.language': 'Language',
    'footer.quickStart': 'Quick start',
    'footer.cli': 'CLI reference',
    'footer.releases': 'Releases',
  },
  vi: {
    'nav.label': 'Điều hướng chính',
    'nav.home': 'Trang chủ Sendrook',
    'nav.download': 'Tải về',
    'nav.docs': 'Tài liệu',
    'nav.github': 'GitHub',
    'lang.switch': 'English',
    'lang.switchLabel': 'Read this page in English',
    'skip': 'Chuyển tới nội dung',
    'footer.license': 'MIT OR Apache-2.0',
    'footer.source': 'Mã nguồn trên GitHub',
    'footer.tagline': 'Ứng dụng gọi API mã nguồn mở chạy trên máy tính của bạn.',
    'footer.label': 'Liên kết trang',
    'footer.product': 'Sản phẩm',
    'footer.project': 'Dự án',
    'footer.language': 'Ngôn ngữ',
    'footer.quickStart': 'Bắt đầu nhanh',
    'footer.cli': 'Tài liệu CLI',
    'footer.releases': 'Các bản phát hành',
  },
};

/** The string for `key` in `lang`, falling back to English, then to the key itself. */
export function t(lang: Lang, key: string): string {
  return ui[lang][key] ?? ui.en[key] ?? key;
}

/** The path of `path` (an English, root-relative path) in `lang`: `/download/` in `vi` is `/vi/download/`. */
export function localePath(lang: Lang, path: string): string {
  const p = path.startsWith('/') ? path : `/${path}`;
  return lang === 'en' ? p : `/vi${p}`;
}

/** The language of a pathname: `vi` under `/vi/`, `en` everywhere else. */
export function langOf(pathname: string): Lang {
  return pathname === '/vi' || pathname.startsWith('/vi/') ? 'vi' : 'en';
}

/** The same page in the other language: `/vi/docs/cli/` gives `/docs/cli/`, `/` gives `/vi/`. */
export function counterpart(pathname: string): string {
  if (langOf(pathname) === 'vi') {
    const rest = pathname.slice('/vi'.length);
    return rest === '' ? '/' : rest;
  }
  return localePath('vi', pathname);
}
