import type { HeaderOrigin } from '../../bindings';
import { t } from '../../i18n';

/** Translated source of a sent or inherited header; collection/folder names stay as the user wrote them. */
export function originLabel(origin: HeaderOrigin): string {
  switch (origin.kind) {
    case 'collection':
      return t('sent-origin-collection', { name: origin.name ?? '' });
    case 'folder':
      return t('sent-origin-folder', { name: origin.name ?? '' });
    case 'request':
      return t('sent-origin-request');
    case 'auto':
      return t('sent-origin-auto');
    case 'auth':
      return t('sent-origin-auth', { name: origin.name ?? '' });
    case 'cookie_jar':
      return t('sent-origin-cookie-jar');
  }
}
