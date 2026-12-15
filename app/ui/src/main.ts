import './lib/styles/tokens.css';
import './lib/styles/components.css';
import './lib/styles/base.css';
import { mount } from 'svelte';
import ApiDesignWindow from './ApiDesignWindow.svelte';
import App from './App.svelte';
import ExtensionsWindow from './ExtensionsWindow.svelte';
import GitWindow from './GitWindow.svelte';
import { startApiDesignMenuBridge, startExtensionsMenuBridge, startGitMenuBridge, startRunnerMenuBridge } from './lib/menu-bridge';
import { lockDocumentScroll } from './lib/scroll-lock';
import LoadTestWindow from './LoadTestWindow.svelte';
import RunnerWindow from './RunnerWindow.svelte';
import SettingsWindow from './SettingsWindow.svelte';
import WorkspacesWindow from './WorkspacesWindow.svelte';

const target = document.getElementById('app');
if (!target) throw new Error('#app root element missing');

/**
 * Dev builds only: `?fixture=<screen>&theme=light|dark` boots the app on sample data for screenshots
 * (`src/dev/`). The branch is compiled out of production builds; a bad screen id is shown on the page.
 */
async function start(root: HTMLElement) {
  // `DEV` follows NODE_ENV, which a build can inherit (e.g. from a test runner); the mode check keeps
  // the branch out of every production-mode build regardless.
  if (import.meta.env.DEV && import.meta.env.MODE !== 'production') {
    const params = new URLSearchParams(window.location.search);
    const screen = params.get('fixture');
    if (screen !== null) {
      const { installFixture } = await import('./dev/fixture');
      try {
        await installFixture(screen, params.get('theme') === 'dark' ? 'dark' : 'light');
      } catch (e) {
        root.textContent = e instanceof Error ? e.message : String(e);
        return;
      }
    }
  }
  // `?view=settings`, `?view=workspaces`, `?view=runner`, `?view=loadtest`, `?view=apidesign`,
  // `?view=git` and `?view=extensions` are their own windows, without the App.
  const view = new URLSearchParams(window.location.search).get('view');
  const component =
    view === 'settings'
      ? SettingsWindow
      : view === 'workspaces'
        ? WorkspacesWindow
        : view === 'runner'
          ? RunnerWindow
          : view === 'loadtest'
            ? LoadTestWindow
            : view === 'apidesign'
              ? ApiDesignWindow
              : view === 'git'
                ? GitWindow
                : view === 'extensions'
                  ? ExtensionsWindow
                  : App;
  mount(component, { target: root });
  // The App runs its own menu bridge; the Runner, the load test, the API Design, the Git and the
  // Extensions windows only take the clicks, and live as long as their page.
  if (view === 'runner' || view === 'loadtest') void startRunnerMenuBridge();
  if (view === 'apidesign') void startApiDesignMenuBridge();
  if (view === 'git') void startGitMenuBridge();
  if (view === 'extensions') void startExtensionsMenuBridge();
}

lockDocumentScroll();
void start(target);
