import { defineRouteMiddleware } from '@astrojs/starlight/route-data';

// Page URLs are directories, so the home link of a locale ends with a slash like every other link.
// The 404 page answers any missing URL and has no address of its own: it gets no canonical, no
// og:url and no language alternates (they would point at /404/, which is not a page).
export const onRequest = defineRouteMiddleware((context) => {
  const route = context.locals.starlightRoute;
  if (!route.siteTitleHref.endsWith('/')) route.siteTitleHref += '/';
  if (route.entry.id !== '404') return;
  route.head = route.head.filter(
    ({ tag, attrs }) =>
      !(tag === 'link' && (attrs?.rel === 'canonical' || attrs?.rel === 'alternate')) &&
      !(tag === 'meta' && attrs?.property === 'og:url'),
  );
});
