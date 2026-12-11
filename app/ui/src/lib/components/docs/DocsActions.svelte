<script lang="ts">
  import { t } from '../../i18n';
  import Icon from '../../ui/Icon.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import { docsEditing, docsPage, openExportMenu } from './docs-view';

  // Toolbar controls of the docs view: the Edit / Preview switch of the collection description (editing
  // brings the Overview back, where the description is) and Export.
</script>

<Segmented
  testid="docs-mode"
  label={t('docs-description-mode')}
  options={[
    { value: 'edit', labelKey: 'docs-description-edit', testid: 'docs-mode-edit' },
    { value: 'preview', labelKey: 'docs-description-preview', testid: 'docs-mode-preview' },
  ]}
  value={$docsEditing ? 'edit' : 'preview'}
  onchange={(mode) => {
    docsEditing.set(mode === 'edit');
    if (mode === 'edit') docsPage.set(null);
  }}
/>
<span class="vsep" aria-hidden="true"></span>
<button
  type="button"
  class="tb lbl"
  data-testid="docs-export"
  aria-haspopup="menu"
  onclick={(e) => {
    const r = e.currentTarget.getBoundingClientRect();
    void openExportMenu({ x: r.left, y: r.bottom });
  }}
>
  <Icon name="share" />
  {t('docs-export')}
</button>
