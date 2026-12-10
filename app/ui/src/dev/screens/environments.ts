// The main window switched to the Environments view: the scopes in the sidebar (Globals, the
// environments with their colour dots and the active mark, the collections with variables, the
// workspace `.env` and the OS environment), Development (green, active) chosen with its variables (a
// secret one, one with a value of this device, one asked when sending, one turned off), its secret
// `accessToken` picked with the requests using it, and which value wins.
import App from '../../App.svelte';
import { foldAuth, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'environments-view',
  async setup(ctx) {
    const { ids } = ctx.data;
    const snapshot = { ...ctx.data.environments, local: { [ids.dev]: { userId: '7' } } };
    ctx.mockIpc({
      env_list: () => snapshot,
      env_usage: (a) => (a.name === 'accessToken' ? 9 : 2),
      env_sources: () => ({ dotenv: { API_KEY: 'local-key' }, os: { HOME: '/Users/demo' } }),
      env_yaml: () => 'name: Development\n',
    });
    ctx.mount(App, {});
    await foldAuth(ctx);
    (await shown('[data-testid="sidebar-view-environments"]'))?.click();
    await shown('[data-testid="env-list-item"]');
    const dev = [...document.querySelectorAll<HTMLElement>('[data-testid="env-list-item"]')].find((e) => e.textContent?.includes('Development'));
    dev?.click();
    (await shown('[data-testid="kv-row"][data-key="accessToken"]'))?.click();
    await shown('[data-testid="env-used-by"]');
  },
} satisfies FixtureScreenModule;
