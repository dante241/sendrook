<script lang="ts">
  // Dev-only Design System pages: every `lib/ui` component in each variant and state, on the live
  // tokens, so a theme or token change can be checked by eye in one place.
  import { t } from '../lib/i18n';
  import Alert from '../lib/ui/Alert.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Card from '../lib/ui/Card.svelte';
  import Check from '../lib/ui/Check.svelte';
  import Empty from '../lib/ui/Empty.svelte';
  import FormRow from '../lib/ui/FormRow.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import IconTile from '../lib/ui/IconTile.svelte';
  import { ICON_NAMES } from '../lib/ui/icons';
  import Kbd from '../lib/ui/Kbd.svelte';
  import Menu from '../lib/ui/Menu.svelte';
  import MethodBadge from '../lib/ui/MethodBadge.svelte';
  import PopUp from '../lib/ui/PopUp.svelte';
  import Radio from '../lib/ui/Radio.svelte';
  import SearchField from '../lib/ui/SearchField.svelte';
  import SectionTabs from '../lib/ui/SectionTabs.svelte';
  import Segmented from '../lib/ui/Segmented.svelte';
  import Sheet from '../lib/ui/Sheet.svelte';
  import StatusPill from '../lib/ui/StatusPill.svelte';
  import Switch from '../lib/ui/Switch.svelte';
  import Table from '../lib/ui/Table.svelte';
  import Tag from '../lib/ui/Tag.svelte';
  import TextField from '../lib/ui/TextField.svelte';
  import Toolbar from '../lib/ui/Toolbar.svelte';
  import ToolbarButton from '../lib/ui/ToolbarButton.svelte';

  let { page }: { page: 'controls' | 'components' | 'foundations' } = $props();

  const POP_OPTIONS = [
    { value: 'json', label: t('ds-pop-json') },
    { value: 'xml', label: t('ds-pop-xml') },
    { value: 'text', label: t('ds-pop-text') },
  ];
  const SEG_OPTIONS = [
    { value: 'pretty', labelKey: 'viewer-mode-pretty' },
    { value: 'raw', labelKey: 'viewer-mode-raw' },
    { value: 'hex', labelKey: 'viewer-mode-hex' },
  ];
  const NAV_OPTIONS = [
    { value: 'requests', labelKey: 'ds-tabs' },
    { value: 'env', labelKey: 'ds-table', count: 2 },
    { value: 'history', labelKey: 'ds-menu' },
  ];
  const TABS = [
    { key: 'params', labelKey: 'editor-tab-params', count: 1, testid: 'ds-tab-params' },
    { key: 'auth', labelKey: 'editor-tab-auth', testid: 'ds-tab-auth' },
    { key: 'headers', labelKey: 'editor-tab-headers', count: 4, testid: 'ds-tab-headers' },
    { key: 'body', labelKey: 'editor-tab-body', testid: 'ds-tab-body' },
    { key: 'settings', labelKey: 'editor-tab-settings', count: 0, testid: 'ds-tab-settings' },
  ];
  const HEADERS = [
    { on: true, name: 'Host', value: 'api.storefront.dev', originKey: 'ds-origin-auto', selected: false },
    { on: true, name: 'X-Tenant', value: 'cv', originKey: 'ds-origin-collection', selected: false },
    { on: true, name: 'Authorization', value: 'Bearer ***', originKey: 'ds-origin-auto', selected: true },
    { on: false, name: 'X-Debug', value: '1', originKey: 'ds-origin-collection', selected: false },
  ];
  const MENU = [
    { id: 'ds-mi-open', label: t('ds-menu-open') },
    { id: 'ds-mi-rename', label: t('ds-menu-rename'), hint: '↵' },
    { id: 'ds-mi-duplicate', label: t('ds-menu-duplicate'), hint: '⌘D' },
    { id: 'ds-mi-curl', label: t('ds-menu-curl'), hint: '⇧⌘C' },
    { id: 'ds-mi-run', label: t('ds-menu-run'), disabled: true },
  ];
  const METHODS = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS', 'PURGE'];
  const TILES = [undefined, 'green', 'orange', 'purple', 'teal', 'gray', 'red'] as const;
  const SURFACES = ['--bg-app', '--bg', '--bg-2', '--bg-3', '--bg-sidebar', '--bg-elev', '--bg-sheet', '--card', '--fill-1', '--fill-2'];
  const TEXT = ['--fg', '--fg-2', '--fg-3', '--fg-ph'];
  const ACCENT = ['--accent', '--accent-hover', '--accent-press', '--accent-soft', '--accent-tint', '--focus', '--ok', '--warn', '--err'];
  const TYPE = ['--fs-small', '--fs-mono', '--fs-chrome', '--fs-title'];
  const SPACING = ['--s05', '--s1', '--s15', '--s2', '--s3', '--s4', '--s5', '--s6', '--s8'];
  const RADII = ['--r-xs', '--r-sm', '--r-md', '--r-lg', '--r-xl', '--r-card', '--r-pill'];
  const SHADOWS = ['--sh-1', '--sh-pop', '--sh-glass', '--sh-modal'];

  let pop = $state('json');
  let name = $state(t('ds-field-value'));
  let empty = $state('');
  let url = $state(t('ds-field-mono'));
  let search = $state(t('ds-search-value'));
  let checked = $state(true);
  let unchecked = $state(false);
  let radio = $state('a');
  let on = $state(true);
  let off = $state(false);
  let seg = $state('pretty');
  let nav = $state('requests');
  let tab = $state('body');
  let sheet = $state(false);
  let alert = $state(false);
</script>

{#snippet heading(key: string, classes: string)}
  <div class="head"><h2>{t(key)}</h2><span class="cls">{classes}</span></div>
{/snippet}

<main class="ds" data-testid="ds-page">
  <header>
    <h1>{t(`ds-${page}-title`)}</h1>
    <span class="lede">{t(`ds-${page}-lede`)}</span>
  </header>

  {#if page === 'controls'}
    <div class="grid">
      <section>
        {@render heading('ds-buttons', '.btn')}
        <Card>
          <FormRow label={t('ds-variants')}>
            <div class="line">
              <Button onclick={() => {}}>{t('ds-normal')}</Button>
              <Button variant="default" onclick={() => {}}>{t('ds-default')}</Button>
              <Button variant="danger" onclick={() => {}}>{t('ds-danger')}</Button>
              <Button variant="plain" onclick={() => {}}>{t('ds-plain')}</Button>
              <Button variant="link" onclick={() => {}}>{t('ds-link')}</Button>
              <Button variant="icon" title={t('ds-add')} onclick={() => {}}><Icon name="plus" /></Button>
            </div>
          </FormRow>
          <FormRow label={t('ds-sizes')}>
            <div class="line">
              <Button size="sm" onclick={() => {}}>{t('ds-small')}</Button>
              <Button onclick={() => {}}>{t('ds-medium')}</Button>
              <Button size="lg" variant="default" onclick={() => {}}>{t('ds-large')}</Button>
            </div>
          </FormRow>
          <FormRow label={t('ds-states')}>
            <div class="line">
              <Button disabled onclick={() => {}}>{t('ds-disabled')}</Button>
              <Button variant="default" disabled onclick={() => {}}>{t('ds-disabled')}</Button>
            </div>
          </FormRow>
        </Card>
      </section>

      <section>
        {@render heading('ds-popups', '.pop')}
        <Card>
          <FormRow label={t('ds-normal')}><PopUp bind:value={pop} options={POP_OPTIONS} aria-label={t('ds-normal')} /></FormRow>
          <FormRow label={t('ds-plain')}><PopUp bind:value={pop} options={POP_OPTIONS} plain aria-label={t('ds-plain')} /></FormRow>
          <FormRow label={t('ds-sizes')}>
            <div class="line">
              <PopUp bind:value={pop} options={POP_OPTIONS} size="sm" aria-label={t('ds-small')} />
              <PopUp bind:value={pop} options={POP_OPTIONS} size="lg" aria-label={t('ds-large')} />
            </div>
          </FormRow>
          <FormRow label={t('ds-disabled')}><PopUp value="json" options={POP_OPTIONS} disabled aria-label={t('ds-disabled')} /></FormRow>
        </Card>
      </section>

      <section>
        {@render heading('ds-fields', '.input · .help · .err')}
        <Card>
          <FormRow label={t('ds-normal')}><TextField bind:value={name} help={t('ds-field-help')} aria-label={t('ds-normal')} /></FormRow>
          <FormRow label={t('ds-mixed')}><TextField bind:value={url} mono aria-label={t('ds-mixed')} /></FormRow>
          <FormRow label={t('ds-states')}>
            <TextField bind:value={empty} invalid help={t('ds-field-error')} aria-label={t('ds-states')} />
          </FormRow>
          <FormRow label={t('ds-disabled')}><TextField value={name} disabled aria-label={t('ds-disabled')} /></FormRow>
          <FormRow label={t('ds-large')}><TextField bind:value={name} size="lg" aria-label={t('ds-large')} /></FormRow>
        </Card>
      </section>

      <section>
        {@render heading('ds-choices', '.check · .switch')}
        <Card>
          <FormRow label={t('ds-checked')}><Check bind:checked>{t('ds-checked')}</Check></FormRow>
          <FormRow label={t('ds-unchecked')}><Check bind:checked={unchecked}>{t('ds-unchecked')}</Check></FormRow>
          <FormRow label={t('ds-mixed')}><Check checked={false} mixed>{t('ds-mixed')}</Check></FormRow>
          <FormRow label={t('ds-disabled')}><Check checked disabled>{t('ds-disabled')}</Check></FormRow>
          <FormRow label={t('ds-radio-a')}>
            <div class="line">
              <Radio bind:group={radio} value="a" name="ds-radio">{t('ds-radio-a')}</Radio>
              <Radio bind:group={radio} value="b" name="ds-radio">{t('ds-radio-b')}</Radio>
            </div>
          </FormRow>
          <FormRow label={t('ds-switch-on')}><Switch bind:checked={on} label={t('ds-switch-on')} /></FormRow>
          <FormRow label={t('ds-switch-off')}><Switch bind:checked={off} label={t('ds-switch-off')} /></FormRow>
        </Card>
      </section>

      <section>
        {@render heading('ds-search', '.search · .seg · .kbd')}
        <Card>
          <FormRow label={t('ds-normal')}><SearchField bind:value={search} count={3} placeholderKey="sidebar-filter-placeholder" /></FormRow>
          <FormRow label={t('ds-states')}><SearchField value="" placeholderKey="sidebar-filter-placeholder" /></FormRow>
          <FormRow label={t('ds-variants')}><Segmented options={SEG_OPTIONS} bind:value={seg} label={t('ds-variants')} /></FormRow>
          <FormRow label={t('ds-tabs')}><Segmented options={NAV_OPTIONS} bind:value={nav} variant="nav" label={t('ds-tabs')} /></FormRow>
          <FormRow label={t('ds-badges')}><span class="line"><Kbd>{t('ds-kbd-send')}</Kbd><Kbd>{t('ds-kbd-copy')}</Kbd><Kbd>{t('ds-kbd-esc')}</Kbd></span></FormRow>
        </Card>
      </section>
    </div>
  {:else if page === 'components'}
    <div class="grid">
      <section class="wide">
        {@render heading('ds-toolbar', '.tbar · .glass-grp · .tb')}
        <div class="frame">
          <Toolbar title={t('ds-toolbar-title')} subtitle={t('ds-toolbar-subtitle')} label={t('ds-toolbar-actions')}>
            <ToolbarButton icon="search" label={t('ds-search')} onclick={() => {}} />
            <ToolbarButton icon="code-xml" label={t('ds-toolbar-actions')} onclick={() => {}} />
            <span class="gsep" aria-hidden="true"></span>
            <ToolbarButton icon="panel-right" label={t('ds-menu')} onclick={() => {}} />
          </Toolbar>
          {@render heading('ds-tabs', '.tabsbar · .utabs')}
          <SectionTabs tabs={TABS} bind:active={tab} testid="ds-tabs" label={t('ds-tabs')}>
            {#snippet trailing()}<StatusPill tone="ok" pill>{t('ds-status-ok')}</StatusPill>{/snippet}
          </SectionTabs>
        </div>
      </section>

      <section>
        {@render heading('ds-badges', '.tag · .st · .kbd · .meth · .tile')}
        <Card>
          <FormRow label={t('ds-tag')}>
            <div class="line">
              <Tag>{t('ds-tag')}</Tag><Tag tone="accent">{t('ds-tag-accent')}</Tag><Tag tone="ok">{t('ds-tag-ok')}</Tag>
              <Tag tone="warn">{t('ds-tag-warn')}</Tag><Tag tone="err">{t('ds-tag-err')}</Tag>
            </div>
          </FormRow>
          <FormRow label={t('ds-states')}>
            <div class="line">
              <StatusPill tone="ok">{t('ds-status-ok')}</StatusPill><StatusPill tone="warn">{t('ds-status-warn')}</StatusPill>
              <StatusPill tone="err">{t('ds-status-err')}</StatusPill>
            </div>
          </FormRow>
          <FormRow label={t('ds-methods')}>
            <div class="line">{#each METHODS as m (m)}<MethodBadge method={m} />{/each}</div>
          </FormRow>
          <FormRow label={t('ds-tiles')}>
            <div class="line">{#each TILES as c (c ?? 'blue')}<IconTile name="folder" color={c} />{/each}</div>
          </FormRow>
          <FormRow label={t('ds-search')}><span class="line"><Kbd>{t('ds-kbd-send')}</Kbd><Kbd>{t('ds-kbd-copy')}</Kbd><Kbd>{t('ds-kbd-esc')}</Kbd></span></FormRow>
        </Card>
      </section>

      <section class="wide">
        {@render heading('ds-table', '.tbl')}
        <div class="frame">
          <Table>
            <thead>
              <tr><th class="cc"></th><th>{t('ds-col-header')}</th><th>{t('ds-col-value')}</th><th>{t('ds-col-origin')}</th></tr>
            </thead>
            <tbody>
              {#each HEADERS as h (h.name)}
                <tr class:on={h.selected}>
                  <td class="cc"><Check checked={h.on} label={h.name} /></td>
                  <td class={['mono', !h.on && 'dim']}>{h.name}</td>
                  <td class={['mono', !h.on && 'dim']}>{h.value}</td>
                  <td class="dim">{t(h.originKey)}</td>
                </tr>
              {/each}
            </tbody>
          </Table>
        </div>
      </section>

      <section>
        {@render heading('ds-menu', '.menu · .mi')}
        <Menu items={MENU} active={2} inline label={t('ds-menu')} onpick={() => {}} />
      </section>

      <section>
        {@render heading('ds-card', '.box · .frow')}
        <Card>
          <FormRow label={t('ds-row-timeout')} hint={t('ds-row-timeout-hint')} id="ds-timeout">
            <TextField value="0" mono aria-labelledby="ds-timeout" />
          </FormRow>
          <FormRow label={t('ds-row-redirects')}><Switch bind:checked={on} label={t('ds-row-redirects')} /></FormRow>
        </Card>
      </section>

      <section>
        {@render heading('ds-empty', '.empty · .side-empty')}
        <Card><Empty><b>{t('ds-empty-title')}</b><span>{t('ds-empty-hint')}</span></Empty></Card>
        <Card>
          <Empty tone="error">
            <span>{t('ds-empty-error')}</span>
            {#snippet action()}<Button size="sm" onclick={() => {}}>{t('ds-normal')}</Button>{/snippet}
          </Empty>
        </Card>
        <Card><Empty side><b>{t('ds-empty-side')}</b></Empty></Card>
      </section>

      <section>
        {@render heading('ds-overlays', '.sheet · .alert · .dim-win')}
        <Card>
          <FormRow label={t('ds-sheet-title')}><Button onclick={() => (sheet = true)}>{t('ds-open-sheet')}</Button></FormRow>
          <FormRow label={t('ds-alert-title')}><Button onclick={() => (alert = true)}>{t('ds-open-alert')}</Button></FormRow>
        </Card>
      </section>
    </div>
  {:else}
    <div class="grid">
      <section class="wide">
        {@render heading('ds-surfaces', '--bg · --fg')}
        <div class="swatches">
          {#each [...SURFACES, ...TEXT] as token (token)}
            <div class="swatch"><span class="chip" style:background="var({token})"></span><span class="cls">{token}</span></div>
          {/each}
        </div>
      </section>
      <section class="wide">
        {@render heading('ds-accent', '--accent · --ok · --warn · --err')}
        <div class="swatches">
          {#each ACCENT as token (token)}
            <div class="swatch"><span class="chip" style:background="var({token})"></span><span class="cls">{token}</span></div>
          {/each}
        </div>
        <div class="line">
          <StatusPill tone="ok">{t('ds-status-ok')}</StatusPill><StatusPill tone="warn">{t('ds-status-warn')}</StatusPill>
          <StatusPill tone="err">{t('ds-status-err')}</StatusPill>
        </div>
      </section>
      <section>
        {@render heading('ds-methods', '.meth')}
        <div class="line">{#each METHODS as m (m)}<MethodBadge method={m} />{/each}</div>
      </section>
      <section>
        {@render heading('ds-tiles', '.tile')}
        <div class="line">{#each TILES as c (c ?? 'blue')}<IconTile name="folder" color={c} />{/each}</div>
      </section>
      <section class="wide">
        {@render heading('ds-icons', 'Icon')}
        <div class="icons">
          {#each ICON_NAMES as icon (icon)}
            <div class="icon"><Icon name={icon} /><span class="cls">{icon}</span></div>
          {/each}
        </div>
      </section>
      <section>
        {@render heading('ds-type', '--fs-*')}
        {#each TYPE as token (token)}
          <div class="sample"><span style:font-size="var({token})">{t('ds-type-sample')}</span><span class="cls">{token}</span></div>
        {/each}
      </section>
      <section>
        {@render heading('ds-spacing', '--s*')}
        {#each SPACING as token (token)}
          <div class="sample"><span class="bar-sample" style:inline-size="var({token})"></span><span class="cls">{token}</span></div>
        {/each}
      </section>
      <section>
        {@render heading('ds-radii', '--r-*')}
        <div class="line">
          {#each RADII as token (token)}
            <div class="swatch"><span class="chip" style:border-radius="var({token})"></span><span class="cls">{token}</span></div>
          {/each}
        </div>
      </section>
      <section>
        {@render heading('ds-shadows', '--sh-*')}
        <div class="line">
          {#each SHADOWS as token (token)}
            <div class="swatch"><span class="chip raised" style:box-shadow="var({token})"></span><span class="cls">{token}</span></div>
          {/each}
        </div>
      </section>
    </div>
  {/if}
</main>

{#if sheet}
  <Sheet titleKey="ds-sheet-title" width="sm" testid="ds-sheet" onclose={() => (sheet = false)}>
    <FormRow label={t('ds-sheet-name')} id="ds-sheet-name"><TextField value="" aria-labelledby="ds-sheet-name" /></FormRow>
    {#snippet footer()}
      <Button onclick={() => (sheet = false)}>{t('ds-cancel')}</Button>
      <Button variant="default" onclick={() => (sheet = false)}>{t('ds-create')}</Button>
    {/snippet}
  </Sheet>
{/if}
{#if alert}
  <Alert
    titleKey="ds-alert-title"
    message={t('ds-alert-message')}
    testid="ds-alert"
    onclose={() => (alert = false)}
    actions={[
      { labelKey: 'ds-alert-confirm', variant: 'default', testid: 'ds-alert-confirm', run: () => (alert = false) },
      { labelKey: 'ds-cancel', variant: 'normal', testid: 'ds-alert-cancel', run: () => (alert = false) },
    ]}
  />
{/if}

<style>
  .ds {
    block-size: 100%;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: var(--s6);
    padding: var(--s8) calc(var(--s8) * 1.75);
    background: var(--bg-2);
    color: var(--fg);
  }
  header {
    display: flex;
    align-items: baseline;
    gap: var(--s3);
  }
  h1 {
    margin: 0;
    font-size: var(--fs-title);
    font-weight: var(--fw-semibold);
  }
  .lede,
  .cls {
    font-size: var(--fs-small);
    color: var(--fg-2);
  }
  .cls {
    font-family: var(--mono);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--s5);
    align-items: start;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    min-width: 0;
  }
  section.wide {
    grid-column: 1 / -1;
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: var(--s2);
  }
  h2 {
    margin: 0;
    font-size: var(--fs-chrome);
    font-weight: var(--fw-semibold);
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s2);
  }
  .frame {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    border-radius: var(--r-md);
    overflow: hidden;
    background: var(--bg);
    box-shadow: var(--sh-1);
  }
  .swatches {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(calc(var(--s8) * 4), 1fr));
    gap: var(--s3);
  }
  .swatch,
  .icon {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--s1);
  }
  .chip {
    inline-size: calc(var(--s8) * 2);
    block-size: calc(var(--s8) * 1.5);
    border-radius: var(--r-md);
    box-shadow: inset 0 0 0 var(--hairline) var(--sep);
  }
  .chip.raised {
    background: var(--bg);
  }
  .icons {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(calc(var(--s8) * 4), 1fr));
    gap: var(--s3);
  }
  .sample {
    display: flex;
    align-items: center;
    gap: var(--s3);
  }
  .bar-sample {
    block-size: var(--s2);
    background: var(--accent);
    border-radius: var(--r-xs);
  }
</style>
