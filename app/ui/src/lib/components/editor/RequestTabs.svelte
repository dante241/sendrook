<script lang="ts">
  import { executeCommand } from '../../commands';
  import { t } from '../../i18n';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import SectionTabs from '../../ui/SectionTabs.svelte';
  import { REQUEST_TABS, wheelScroll, type RequestTab } from './request-tabs';

  // The one row of section tabs of the request pane, each with the count of its enabled rows (none
  // for zero), and the Cookies link and code snippet button at its end. Tabs in `filled` (Body, Docs)
  // show a dot when the request has that content. A vertical wheel over the tabs scrolls them
  // sideways and a focused tab is scrolled into view when the pane is narrow.
  let {
    selected,
    counts,
    filled = {},
    tabId,
    panelId,
    onselect,
  }: {
    selected: RequestTab;
    counts: Partial<Record<RequestTab, number>>;
    filled?: Partial<Record<RequestTab, boolean>>;
    /** DOM id of the tab for `key`. */
    tabId: (key: RequestTab) => string;
    panelId: string;
    onselect: (key: RequestTab) => void;
  } = $props();

  const LABELS: Record<RequestTab, string> = {
    params: 'editor-tab-params',
    auth: 'editor-tab-auth',
    headers: 'editor-tab-headers',
    body: 'editor-tab-body',
    settings: 'editor-tab-settings',
    docs: 'editor-tab-docs',
    examples: 'editor-tab-examples',
  };

  const tabs = $derived(
    REQUEST_TABS.map((key) => ({
      key,
      labelKey: LABELS[key],
      count: counts[key],
      testid: `req-tab-${key}`,
      countTestid: 'req-tab-count',
      dot: filled[key] ?? false,
      dotTestid: 'req-tab-dot',
      id: tabId(key),
      controls: panelId,
    })),
  );

  function strip(host: HTMLElement) {
    const list = host.querySelector<HTMLElement>('[role="tablist"]');
    if (!list) return;
    // Not passive: the wheel is consumed only when the row actually scrolls.
    const onWheel = (e: WheelEvent) => wheelScroll(list, e);
    const onFocus = (e: FocusEvent) => (e.target as HTMLElement).scrollIntoView({ block: 'nearest', inline: 'nearest' });
    list.addEventListener('wheel', onWheel, { passive: false });
    list.addEventListener('focusin', onFocus);
    return () => {
      list.removeEventListener('wheel', onWheel);
      list.removeEventListener('focusin', onFocus);
    };
  }
</script>

<div class="host" {@attach strip}>
  <SectionTabs {tabs} active={selected} testid="request-tabs" label={t('editor-tabs-label')} onchange={onselect}>
    {#snippet trailing()}
      <Button variant="link" size="sm" testid="cookies-open" onclick={() => executeCommand('cookies-open')}>
        {t('cookies-title')}
      </Button>
      <Button variant="icon" testid="request-snippet" title={t('editor-snippet')} onclick={() => executeCommand('request-code')}>
        <Icon name="code-xml" size={15} />
      </Button>
    {/snippet}
  </SectionTabs>
</div>

<style>
  .host {
    display: contents;
  }
  /* One row that scrolls sideways when the pane is narrow (wheel, trackpad, or focus), with no
     scrollbar drawn over the labels; tabs keep their full label instead of shrinking. */
  .host :global(.utabs) {
    flex-wrap: nowrap;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
  }
  .host :global(.utabs)::-webkit-scrollbar {
    display: none;
  }
  .host :global(.utabs > button) {
    flex-shrink: 0;
    white-space: nowrap;
  }
</style>
