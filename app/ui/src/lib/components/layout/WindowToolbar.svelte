<script lang="ts">
  // The one toolbar row over the content area of a workspace window: title and subtitle of a view that
  // has one (environments, docs, a multi-item selection), the request tabs over the requests (after the
  // title of a selection; a view without tabs shows its title in their place), the free space, then the
  // view's own controls. No window action buttons: the palette opens with its shortcut and the View menu,
  // the code snippet from the section tab row, the inspector from the View menu and its shortcut. The row
  // and its free space drag the window (the title bar is overlaid), the tabs and buttons do not; with the
  // sidebar hidden it leaves room for the traffic lights and carries the sidebar toggle.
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
    ontogglesidebar: () => void;
    /** The request tabs, right after the title. */
    tabs?: Snippet;
    /** The view's own controls at the end of the row. */
    children?: Snippet;
  }

  let { title, subtitle, sidebarHidden, lights, ontogglesidebar, tabs, children }: Props = $props();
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
</header>

