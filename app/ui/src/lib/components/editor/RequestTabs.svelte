<script lang="ts" generics="K extends string = RequestTab">
  import { executeCommand } from '../../commands';
  import { t } from '../../i18n';
  import Button from '../../ui/Button.svelte';
  import SectionTabs from '../../ui/SectionTabs.svelte';
  import ToolbarButton from '../../ui/ToolbarButton.svelte';
  import { REQUEST_TABS, type RequestTab } from './request-tabs';

  // The one row of section tabs of the request pane, labels only (no row counts, so switching requests
  // never moves them); tabs the pane has no room for move into the row's More menu. At the end of the
  // row, past a separator so it never reads as one more tab, the Cookies link, then the code snippet
  // button. Tabs in `filled` (Body, Scripts, Docs) show a small ring when the request has that content, and
  // keep its room when it has none. `tabs` replaces the HTTP sections (another request kind's editor).
  let {
    tabs: sections,
    selected,
    filled = {},
    tabId,
    panelId,
    onselect,
  }: {
    /** The tabs in order with their Fluent label keys; the HTTP sections when absent. */
    tabs?: readonly { key: K; labelKey: string }[];
    selected: K;
    filled?: Partial<Record<K, boolean>>;
    /** DOM id of the tab for `key`. */
    tabId: (key: K) => string;
    panelId: string;
    onselect: (key: K) => void;
  } = $props();

  const LABELS: Record<RequestTab, string> = {
    params: 'editor-tab-params',
    auth: 'editor-tab-auth',
    headers: 'editor-tab-headers',
    body: 'editor-tab-body',
    scripts: 'editor-tab-scripts',
    settings: 'editor-tab-settings',
    docs: 'editor-tab-docs',
    examples: 'editor-tab-examples',
  };

  const http = REQUEST_TABS.map((key) => ({ key, labelKey: LABELS[key] }));
  const tabs = $derived(
    (sections ?? (http as unknown as readonly { key: K; labelKey: string }[])).map(({ key, labelKey }) => ({
      key,
      labelKey,
      testid: `req-tab-${key}`,
      dot: filled[key],
      dotTestid: 'req-tab-dot',
      id: tabId(key),
      controls: panelId,
    })),
  );
</script>

<SectionTabs {tabs} active={selected} testid="request-tabs" label={t('editor-tabs-label')} overflow onchange={onselect}>
  {#snippet trailing()}
    <span class="vsep" data-testid="request-tabs-sep" aria-hidden="true"></span>
    <Button variant="link" size="sm" testid="cookies-open" onclick={() => executeCommand('cookies-open')}>
      {t('cookies-title')}
    </Button>
    <ToolbarButton icon="code-xml" testid="request-snippet" label={t('editor-snippet')} onclick={() => executeCommand('request-code')} />
  {/snippet}
</SectionTabs>

