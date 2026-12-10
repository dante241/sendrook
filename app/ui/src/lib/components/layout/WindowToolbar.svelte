<script lang="ts">
  // The one toolbar row over the content area of a workspace window: title and subtitle of a view that
  // has one (environments, docs, a multi-item selection), the request tabs over the requests (after the
  // title of a selection; a view without tabs shows its title in their place), the free space, then the
  // window actions in a glass group. The row and its free space drag the window (the title bar is
  // overlaid), the tabs and buttons do not; with the sidebar hidden it leaves room for the traffic
  // lights and carries the sidebar toggle.
  import type { Snippet } from 'svelte';
  import { t } from '../../i18n';
  import ToolbarButton from '../../ui/ToolbarButton.svelte';

  interface Props {
    /** Already translated; empty when the area has no title, and no title block is drawn then. */
    title: string;
    subtitle: string;
    /** The sidebar is hidden: show its toggle here. */
    sidebarHidden: boolean;
    /** The overlaid traffic lights sit over the start of the bar. */
    lights: boolean;
    /** The snippet action applies (a request is shown). */
    snippet: boolean;
    ontogglesidebar: () => void;
    onpalette: () => void;
    onsnippet: () => void;
    ontoggleinspector: () => void;
    /** The request tabs, right after the title. */
    tabs?: Snippet;
    /** Extra controls before the action group. */
    children?: Snippet;
    /** The window action group is shown (a view with its own controls leaves it out). */
    actions?: boolean;
  }

  let { title, subtitle, sidebarHidden, lights, snippet, ontogglesidebar, onpalette, onsnippet, ontoggleinspector, tabs, children, actions = true }: Props = $props();
</script>

<header
  class="tbar unified"
  data-testid="toolbar"
  data-tauri-drag-region
  style:padding-inline-start={lights ? 'var(--w-traffic)' : undefined}
>
  {#if sidebarHidden}
    <ToolbarButton icon="panel-left" label={t('app-sidebar-show')} testid="sidebar-toggle" onclick={ontogglesidebar} />
  {/if}
  {#if title}
    <span class="title" {title} data-tauri-drag-region>
      <b data-testid="toolbar-title" data-tauri-drag-region>{title}</b>
      <span data-testid="toolbar-subtitle" data-tauri-drag-region>{subtitle}</span>
    </span>
  {/if}
  {@render tabs?.()}
  <span class="sp" data-tauri-drag-region></span>
  {@render children?.()}
  {#if actions}<span class="glass-grp" role="toolbar" aria-label={t('app-toolbar-actions')}>
    <ToolbarButton icon="search" label={t('app-toolbar-palette')} testid="toolbar-palette" onclick={onpalette} />
    <ToolbarButton icon="code-xml" label={t('app-toolbar-snippet')} testid="toolbar-snippet" disabled={!snippet} onclick={onsnippet} />
    <span class="gsep" aria-hidden="true"></span>
    <!-- Like the sidebar toggle, a plain toolbar button: the pane itself shows the state. -->
    <ToolbarButton icon="panel-right" label={t('app-toolbar-inspector')} testid="toolbar-inspector" onclick={ontoggleinspector} />
  </span>{/if}
</header>

