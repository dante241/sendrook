<script lang="ts">
  import { executeCommand } from '../../commands';
  import { t } from '../../i18n';
  import Button from '../../ui/Button.svelte';
  import SectionTabs from '../../ui/SectionTabs.svelte';
  import ToolbarButton from '../../ui/ToolbarButton.svelte';
  import { REQUEST_TABS, type RequestTab } from './request-tabs';

  // The one row of section tabs of the request pane, each with the count of its enabled rows (none
  // for zero); tabs the pane has no room for move into the row's More menu. At the end of the row, past
  // a separator so it never reads as one more tab, the Cookies link, then the code snippet button. Tabs
  // in `filled` (Body, Scripts, Docs) show a dot when the request has that content.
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
    scripts: 'editor-tab-scripts',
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

