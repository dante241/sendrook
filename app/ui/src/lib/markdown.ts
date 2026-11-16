// Markdown descriptions → sanitised HTML. Loaded only through `import()` so `marked` and `dompurify`
// stay out of the startup bundle. Raw HTML in the source shows as text, images are dropped (their alt
// text stays), and the output passes a strict DOMPurify allowlist: no scripts, styles, forms, embedded
// content, ids, classes or event handlers; a link keeps its `href` only for `http:`, `https:` or `#`.

import DOMPurify from 'dompurify';
import { Marked } from 'marked';

const escapeHtml = (text: string) =>
  text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');

const marked = new Marked({
  gfm: true,
  async: false,
  renderer: {
    html: ({ text }) => escapeHtml(text),
    image: ({ text }) => escapeHtml(text),
  },
});

const ALLOWED_TAGS = [
  'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'p', 'br', 'hr', 'ul', 'ol', 'li', 'blockquote', 'pre', 'code',
  'strong', 'em', 'del', 'a', 'table', 'thead', 'tbody', 'tr', 'th', 'td',
];

const PURIFY = {
  ALLOWED_TAGS,
  ALLOWED_ATTR: ['href', 'title', 'align', 'start'],
  ALLOWED_URI_REGEXP: /^(?:https?:|#)/i,
  ALLOW_DATA_ATTR: false,
  ALLOW_ARIA_ATTR: false,
};

/** `md` rendered as HTML that is safe to insert into the app's document. */
export async function renderMarkdown(md: string): Promise<string> {
  const html = marked.parse(md, { async: false });
  return DOMPurify.sanitize(html, PURIFY);
}
