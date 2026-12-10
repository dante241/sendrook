<script lang="ts">
  // Dev-only Design System pages, laid out like the DSControls, DSComponents and DSFoundations artboards:
  // every `lib/ui` component in each variant and state, on the live tokens. States the artboards do not
  // draw sit under "More states", below the artboard.
  import { t } from '../lib/i18n';
  import Alert from '../lib/ui/Alert.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Card from '../lib/ui/Card.svelte';
  import Check from '../lib/ui/Check.svelte';
  import Empty from '../lib/ui/Empty.svelte';
  import FormRow from '../lib/ui/FormRow.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import IconTile from '../lib/ui/IconTile.svelte';
  import type { IconName } from '../lib/ui/icons';
  import Kbd from '../lib/ui/Kbd.svelte';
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

  /** Class and token names shown as code captions. */
  const CODE = {
    btn: '.btn',
    fields: '.input · .field · .help',
    selects: '.select · .pop · .menu',
    choices: 'input[type=checkbox] · radio · .switch',
    search: '.search · .stepper · .seg',
    kv: '.tbl + inputs',
    grouped: '.box + .frow',
    stacked: '.field',
    row: '.row',
    tabs: '.tabs · .tbar · .tb',
    badges: '.tag · .st · .kbd',
    menu: '.menu · .mi',
    sheet: '.sheet-head · -body · -foot',
    alert: '.alert',
    toast: '.toast · .empty',
    code: '--c-key · --c-str · --c-num · --c-kw · --c-dim · .var · .var.bad',
  };
  /** Sample values of the artboards (data, not UI copy). */
  const SAMPLE = {
    baseUrl: 'https://api.cv.local',
    timeout: '30000',
    clientId: 'sendrook desktop',
    workspaceId: '01JE8Y…',
    secret: 'hunter2hunter2',
    search: 'token',
    key: 'Accept',
    value: 'application/json',
    session: 'X-Session',
    chain: '{{response("Login").body.token}}',
    zero: '0',
    staging: 'Staging',
    collection: 'Users API',
    renaming: 'Renaming…',
    getTab: 'Get JSON',
    postTab: 'Post JSON',
    baseVar: '{{baseUrl}}',
    userVar: '{{userId}}',
    expandVar: '{{expand}}',
    traceVar: '{{traceId}}',
    users: '/users/',
    expand: '?expand=',
  };
  const KEYS = { send: '⌘↵', sendSpaced: '⌘ ↵', copy: '⇧ ⌘ C', esc: 'Esc', rename: '↵', dup: '⌘D', curl: '⇧⌘C', trash: '⌘⌫' };
  const METH = { get: 'GET', post: 'POST' };
  const HDRS = [
    { k: 'Host', v: 'httpbin.org', origin: 'ds-tag-auto' },
    { k: 'X-Tenant', v: 'cv', origin: 'ds-tag-collection', tag: true },
    { k: 'Authorization', v: 'Bearer ***', origin: 'ds-origin-auth', on: true },
    { k: 'X-Debug', v: '1', origin: 'ds-origin-off', off: true },
  ];
  const MARK = { check: '✓', dot: '●', x: '×', undo: '↺', up: '▲', down: '▼', minus: '−', count: 23, five: '5', m: 'M' };

  const AUTH = ['ds-auth-inherit', 'ds-auth-none', 'ds-auth-basic', 'ds-auth-bearer', 'ds-auth-oauth', 'ds-auth-aws'];
  const ENVS = ['ds-env-development', 'ds-env-staging', 'ds-env-production'].map((k) => ({ value: k, label: t(k) }));
  const EXPORTS = [
    { value: 'curl', label: 'cURL' },
    { value: 'postman', label: 'Postman' },
  ];
  const PROXIES = ['ds-proxy-system', 'ds-proxy-pac', 'ds-proxy-manual', 'ds-proxy-none'];
  const SEG = [
    { value: 'pretty', labelKey: 'viewer-mode-pretty' },
    { value: 'tree', labelKey: 'ds-tree' },
    { value: 'raw', labelKey: 'viewer-mode-raw' },
    { value: 'hex', labelKey: 'viewer-mode-hex' },
  ];
  const SEG_SMALL = [
    { value: 'small', labelKey: 'ds-small' },
    { value: 'seg', labelKey: 'ds-segmented' },
  ];
  const NAV = [
    { value: 'requests', labelKey: 'ds-sections' },
    { value: 'table', labelKey: 'ds-table', count: 2 },
    { value: 'menu', labelKey: 'ds-menu' },
  ];
  const TABS = [
    { key: 'params', labelKey: 'editor-tab-params', count: 1, testid: 'ds-tab-params' },
    { key: 'auth', labelKey: 'editor-tab-auth', testid: 'ds-tab-auth' },
    { key: 'body', labelKey: 'editor-tab-body', testid: 'ds-tab-body' },
    { key: 'settings', labelKey: 'editor-tab-settings', testid: 'ds-tab-settings' },
  ];
  const POP = [
    { value: 'json', label: 'JSON' },
    { value: 'xml', label: 'XML' },
  ];
  const ENV_DOTS = ['env-green', 'env-amber', 'env-red', 'env-gray'];

  const SURFACES = [
    { key: 'ds-sf-window', token: '--bg', hex: '#FFFFFF / #1E1E20' },
    { key: 'ds-sf-grouped', token: '--bg-2', hex: '#F5F5F7 / #2A2A2D' },
    { key: 'ds-sf-raised', token: '--bg-3', hex: '#EDEDF0 / #333336' },
    { key: 'ds-sf-sheet', token: '--bg-sheet', hex: '#F4F4F6 / #2C2C2E' },
    { key: 'ds-sf-sidebar', token: '--bg-sidebar', hex: '' },
    { key: 'ds-sf-toolbar', token: '--bg-toolbar', hex: '#F7F7F8 / #2A2A2D' },
  ];
  const TEXTS = [
    { key: 'ds-text-primary', token: '--fg', cls: 'fg1', spec: '--fg · #1D1D1F / #F2F2F7', strong: true },
    { key: 'ds-text-secondary', token: '--fg-2', cls: 'fg2', spec: '--fg-2 · #5F5F66 / #ABABB2', strong: true },
    { key: 'ds-text-tertiary', token: '--fg-3', cls: 'fg3', spec: '--fg-3 · #6E6E73 / #98989F', strong: true },
    { key: 'ds-text-placeholder', token: '--fg-ph', cls: 'fgph', spec: '--fg-ph · #76767B / #8A8A90', strong: false },
  ];
  const ACCENTS = [
    { key: 'accent', token: '--accent', spec: '#0A64D6 / #2472E0', on: true },
    { key: 'ds-accent-hover', token: '--accent-hover', spec: '', on: true },
    { key: 'ds-accent-pressed', token: '--accent-press', spec: '', on: true },
    { key: 'ds-accent-soft', token: '--accent-soft', spec: '', on: false },
  ];
  const STATUSES = [
    { tone: 'ok', key: 'ds-status-ok', token: '--ok' },
    { tone: 'warn', key: 'ds-status-warning', token: '--warn' },
    { tone: 'err', key: 'ds-status-err', token: '--err' },
  ] as const;
  const METHODS = [
    { method: 'GET', key: 'ds-m-list', token: '--m-get' },
    { method: 'POST', key: 'ds-m-create', token: '--m-post' },
    { method: 'PUT', key: 'ds-m-replace', token: '--m-put' },
    { method: 'PATCH', key: 'ds-m-rename', token: '--m-patch' },
    { method: 'DELETE', key: 'ds-m-delete', token: '--m-del' },
    { method: 'GQL', cls: 'm-gql', key: 'ds-m-countries', token: '--m-gql' },
    { method: 'WS', cls: 'm-stream', key: 'ds-m-chat', token: '--m-stream' },
    { method: 'MCP', cls: 'm-other', key: 'ds-m-tools', token: '--m-other' },
  ];
  const CODE_LINES = 7;
  const INDENT = '\u00a0\u00a0';
  const JSON_SAMPLE = { name: '"name"', sendrook: '"Sendrook"', count: '"count"', n: '42', active: '"active"', yes: 'true', owner: '"owner"', trace: '"trace"' };
  const ENVIRONMENTS = [
    { dot: 'env-green', key: 'ds-env-development', token: '--env-green' },
    { dot: 'env-amber', key: 'ds-env-staging', token: '--env-amber' },
    { dot: 'env-red', key: 'ds-env-production', token: '--env-red' },
    { dot: 'env-gray', key: 'ds-env-globals', token: '--env-gray' },
  ];
  const TYPE = [
    { key: 'ds-type-large', cls: 'large' },
    { key: 'ds-type-title1', cls: 'title1' },
    { key: 'ds-type-title2', cls: 'title2' },
    { key: 'ds-type-title3', cls: 'title3' },
    { key: 'ds-type-body', cls: 'body' },
    { key: 'ds-type-callout', cls: 'callout' },
    { key: 'ds-type-caption', cls: 'caption' },
    { key: 'ds-type-mono', cls: 'mono' },
  ];
  const SPACES = ['--s1', '--s2', '--s3', '--s4', '--s5', '--s6', '--s8'].map((name, i) => ({
    name,
    px: `${[4, 8, 12, 16, 20, 24, 32][i]}px`,
  }));
  const RADII = [
    { key: 'ds-radius-field', radius: 'var(--r-md)', shadow: 'var(--sh-1)' },
    { key: 'ds-radius-control', radius: 'var(--r-pill)', shadow: 'var(--sh-1)' },
    { key: 'ds-radius-card', radius: 'var(--r-card)', shadow: 'var(--sh-1)' },
    { key: 'ds-radius-window', radius: 'calc(var(--r-sm) * 3)', shadow: 'var(--sh-pop)' },
    { key: 'ds-radius-sheet', radius: 'calc(var(--s1) * 5.5)', shadow: 'var(--sh-modal)' },
  ];
  const TILES: { color?: 'gray' | 'green' | 'orange' | 'purple' | 'red' | 'teal'; icon: IconName; key: string }[] = [
    { icon: 'folder', key: 'ds-tile-blue' },
    { color: 'green', icon: 'check', key: 'ds-tile-green' },
    { color: 'orange', icon: 'circle-alert', key: 'ds-tile-orange' },
    { color: 'purple', icon: 'sparkles', key: 'ds-tile-purple' },
    { color: 'teal', icon: 'globe', key: 'ds-tile-teal' },
    { color: 'gray', icon: 'settings', key: 'ds-tile-gray' },
    { color: 'red', icon: 'x', key: 'ds-tile-red' },
  ];
  const ICONS = [
    ['ds-icon-search', 'search'],
    ['ds-icon-snippet', 'code-xml'],
    ['ds-icon-assistant', 'sparkles'],
    ['ds-icon-inspector', 'panel-right'],
    ['ds-icon-sidebar', 'panel-left'],
    ['ds-icon-copy', 'copy'],
    ['ds-icon-save', 'arrow-down-to-line'],
    ['ds-icon-example', 'bookmark'],
    ['ds-icon-compare', 'arrow-left-right'],
    ['ds-icon-share', 'share'],
    ['ds-icon-folder', 'folder'],
    ['ds-icon-branch', 'git-branch'],
    ['ds-icon-pin', 'pin'],
    ['ds-icon-trust', 'shield-check'],
    ['ds-icon-run', 'play'],
    ['ds-icon-warning', 'triangle-alert'],
  ];
  const SPECS = [
    ['ds-heights', 'ds-heights-spec'],
    ['ds-rows', 'ds-rows-spec'],
    ['ds-bars', 'ds-bars-spec'],
  ];

  let auth = $state('ds-auth-oauth');
  let env = $state('ds-env-development');
  let exp = $state('curl');
  let pop = $state('json');
  let baseUrl = $state(SAMPLE.baseUrl);
  let timeout = $state(SAMPLE.timeout);
  let clientId = $state(SAMPLE.clientId);
  let secret = $state(SAMPLE.secret);
  let unchecked = $state(false);
  let checked = $state(true);
  let follow = $state(true);
  let lang = $state('system');
  let swOff = $state(false);
  let swOn = $state(true);
  let query = $state('');
  let history = $state(SAMPLE.search);
  let iter = $state(3);
  let seg = $state('pretty');
  let segSmall = $state('small');
  let nav = $state('requests');
  let kvOn = $state(true);
  let sessionOn = $state(true);
  let kvKey = $state(SAMPLE.key);
  let kvValue = $state(SAMPLE.value);
  let tls = $state(true);
  let proxy = $state('ds-proxy-system');
  let zero = $state(SAMPLE.zero);
  let envName = $state(SAMPLE.staging);
  let color = $state('env-amber');
  let rename = $state(SAMPLE.renaming);
  let tab = $state('body');
  let rows = $state([true, true, true, false]);
  let large = $state(SAMPLE.staging);
  let sheet = $state(false);
  let alert = $state(false);
</script>

{#snippet heading(key: string, code: string)}
  <div class="head"><h2 class="h2">{t(key)}</h2><span class="mono cap">{code}</span></div>
{/snippet}
{#snippet updown()}
  <span class="chev" aria-hidden="true"
    ><svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor"><path d="M7 9l5-5 5 5M7 15l5 5 5-5"></path></svg></span
  >
{/snippet}
{#snippet glyph()}
  <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3.5 12l16-7.5-5.5 16-2.8-6.2z"></path></svg>
{/snippet}

<main class="ds" data-testid="ds-page">
  {#if page === 'controls'}
    <div class="page">
      <header class="top">
        <h1>{t('ds-controls-title')}</h1>
        <span class="cap lede">{t('ds-controls-lede')}</span>
      </header>

      <div class="grid two">
        <section class="box panel">
          {@render heading('ds-buttons', CODE.btn)}
          <div class="line">
            <Button onclick={() => {}}>{t('ds-cancel')}</Button>
            <Button variant="default" onclick={() => {}}>{t('ds-send')} <Kbd>{KEYS.send}</Kbd></Button>
            <Button variant="danger" onclick={() => {}}>{t('ds-delete')}</Button>
            <Button variant="plain" onclick={() => {}}>{t('ds-learn-more')}</Button>
            <Button disabled onclick={() => {}}>{t('ds-disabled')}</Button>
          </div>
          <div class="line">
            <Button size="sm" onclick={() => {}}>{t('ds-small')}</Button>
            <Button onclick={() => {}}>{t('ds-regular')}</Button>
            <Button size="lg" onclick={() => {}}>{t('ds-large')}</Button>
            <button type="button" class="btn xl def">{t('ds-extra-large')}</button>
            <Button variant="icon" title={t('ds-add')} onclick={() => {}}><Icon name="plus" size={14} /></Button>
            <ToolbarButton icon="search" label={t('ds-toolbar-button')} onclick={() => {}} />
          </div>
          <p class="cap dnote">{t('ds-buttons-note')}</p>
        </section>

        <section class="box panel">
          {@render heading('ds-fields', CODE.fields)}
          <div class="fields">
            <label class="field"><span class="lab">{t('ds-name')}</span><input class="input" placeholder={t('ds-name-placeholder')} /></label>
            <label class="field"><span class="lab">{t('ds-base-url')}</span><TextField bind:value={baseUrl} /></label>
            <label class="field"
              ><span class="lab">{t('ds-timeout')}</span><input class="input focus" bind:value={timeout} /><span class="help"
                >{t('ds-timeout-help')}</span
              ></label
            >
            <label class="field"
              ><span class="lab">{t('ds-client-id')}</span><input class="input err" aria-invalid="true" bind:value={clientId} /><span
                class="help err">{MARK.dot} {t('ds-client-id-error')}</span
              ></label
            >
            <label class="field"
              ><span class="lab">{t('ds-workspace-id')}</span><TextField value={SAMPLE.workspaceId} disabled /><span class="help"
                >{t('ds-workspace-id-help')}</span
              ></label
            >
            <label class="field"
              ><span class="lab">{t('ds-client-secret')}</span><span class="fld secret"
                ><input type="password" bind:value={secret} aria-label={t('ds-client-secret')} /><button
                  type="button"
                  class="tb reveal"
                  aria-label={t('ds-reveal')}><Icon name="eye" size={14} /></button
                ></span
              ></label
            >
            <div class="field span">
              <span class="lab">{t('ds-url-vars')}</span>
              <span class="fld lg mono"
                ><span class="var">{SAMPLE.baseVar}</span>{SAMPLE.users}<span class="var">{SAMPLE.userVar}</span>{SAMPLE.expand}<span
                  class="var bad">{SAMPLE.expandVar}</span
                ></span
              >
              <span class="help">{t('ds-url-vars-help')}</span>
            </div>
            <label class="field span"
              ><span class="lab">{t('ds-description')}</span><textarea class="input area" placeholder={t('ds-description-placeholder')}
              ></textarea></label
            >
          </div>
        </section>

        <section class="box panel">
          {@render heading('ds-selects', CODE.selects)}
          <div class="line wide">
            <label class="field"
              ><span class="lab">{t('ds-auth-native')}</span><span class="select"
                ><select bind:value={auth} aria-label={t('ds-auth-type')}
                  >{#each AUTH as k (k)}<option value={k}>{t(k)}</option>{/each}</select
                >{@render updown()}</span
              ></label
            >
            <label class="field"
              ><span class="lab">{t('ds-environment')}</span><span class="pop env-pop"
                ><span class="dotc env-green" aria-hidden="true"></span>{t(env)}{@render updown()}<select
                  bind:value={env}
                  aria-label={t('ds-environment')}>{#each ENVS as o (o.value)}<option value={o.value}>{o.label}</option>{/each}</select
                ></span
              ></label
            >
            <div class="field">
              <span class="lab">{t('ds-plain-toolbar')}</span>
              <PopUp bind:value={exp} options={EXPORTS} plain aria-label={t('ds-export')} />
            </div>
          </div>
          <div class="line top-align wide">
            <div class="menu static open-menu" role="listbox" aria-label={t('ds-open-popup')}>
              <div class="mi" role="option" aria-selected="false">{t('ds-menu-inherit')}</div>
              <div class="mi" role="option" aria-selected="false">{t('ds-menu-none')}</div>
              <div class="msep"></div>
              <div class="mi" role="option" aria-selected="false">{t('ds-auth-basic')}</div>
              <div class="mi" role="option" aria-selected="false">{t('ds-menu-bearer')}</div>
              <div class="mi on" role="option" aria-selected="true">{MARK.check} {t('ds-auth-oauth')}</div>
              <div class="mi off" role="option" aria-selected="false" aria-disabled="true">{t('ds-menu-hawk')}</div>
            </div>
            <p class="cap dnote grow">{t('ds-selects-note')}</p>
          </div>
        </section>

        <section class="box panel">
          {@render heading('ds-choices', CODE.choices)}
          <div class="cols3">
            <div class="col">
              <Check bind:checked={unchecked}>{t('ds-unchecked')}</Check>
              <Check bind:checked>{t('ds-checked')}</Check>
              <Check checked={false} mixed>{t('ds-mixed')}</Check>
              <Check checked={false} disabled>{t('ds-disabled')}</Check>
              <Check bind:checked={follow}><span class="stack">{t('ds-follow')}<small>{t('ds-follow-hint')}</small></span></Check>
            </div>
            <div class="col" role="radiogroup" aria-label={t('ds-language')}>
              <Radio bind:group={lang} value="system" name="ds-lang">{t('ds-lang-system')}</Radio>
              <Radio bind:group={lang} value="vi" name="ds-lang"><span lang="vi">{t('ds-lang-vi')}</span></Radio>
              <Radio bind:group={lang} value="en" name="ds-lang">{t('ds-lang-en')}</Radio>
              <Radio bind:group={lang} value="ja" name="ds-lang" disabled>{t('ds-lang-ja')}</Radio>
            </div>
            <div class="col">
              <label class="check"><Switch bind:checked={swOff} label={t('ds-off')} />{t('ds-off')}</label>
              <label class="check"><Switch bind:checked={swOn} label={t('ds-on')} />{t('ds-on')}</label>
              <label class="check"><Switch checked={false} disabled label={t('ds-disabled')} />{t('ds-disabled')}</label>
            </div>
          </div>
          <p class="cap dnote">{t('ds-choices-note')}</p>
        </section>

        <section class="box panel">
          {@render heading('ds-search', CODE.search)}
          <div class="line wide searches">
            <SearchField bind:value={query} placeholderKey="ds-search-placeholder" />
            <SearchField bind:value={history} count={MARK.count} placeholderKey="ds-search-placeholder" aria-label={t('ds-search-history')} />
          </div>
          <div class="line wider">
            <span class="stepper"
              ><input class="input mono iter" value={iter} aria-label={t('ds-iterations')} /><span class="arrows"
                ><button type="button" aria-label={t('ds-increase')} onclick={() => iter++}>{MARK.up}</button><button
                  type="button"
                  aria-label={t('ds-decrease')}
                  onclick={() => (iter = Math.max(1, iter - 1))}>{MARK.down}</button
                ></span
              ></span
            >
            <Segmented options={SEG} bind:value={seg} label={t('ds-view')} />
            <Segmented options={SEG_SMALL} bind:value={segSmall} size="sm" label={t('ds-segmented')} />
          </div>
          <p class="cap dnote">{t('ds-search-note')}</p>
        </section>

        <section class="box panel">
          {@render heading('ds-kv', CODE.kv)}
          <div class="kv">
            <Table>
              <thead><tr><th class="cc"></th><th>{t('ds-key')}</th><th>{t('ds-value')}</th><th class="rm"></th></tr></thead>
              <tbody>
                <tr>
                  <td class="cc"><Check bind:checked={kvOn} label={t('ds-enable', { name: SAMPLE.key })} /></td>
                  <td><input class="input mono cell" bind:value={kvKey} aria-label={t('ds-key')} /></td>
                  <td><input class="input mono cell" bind:value={kvValue} aria-label={t('ds-value')} /></td>
                  <td><button type="button" class="tb rm-btn" aria-label={t('ds-remove')}>{MARK.minus}</button></td>
                </tr>
                <tr>
                  <td class="cc"><Check bind:checked={sessionOn} label={t('ds-enable', { name: SAMPLE.session })} /></td>
                  <td class="mono">{SAMPLE.session}</td>
                  <td class="mono"><span class="var">{SAMPLE.chain}</span></td>
                  <td><button type="button" class="tb rm-btn" aria-label={t('ds-remove')}>{MARK.minus}</button></td>
                </tr>
                <tr>
                  <td class="cc"></td>
                  <td><input class="input mono cell" placeholder={t('ds-add-header')} aria-label={t('ds-new-key')} /></td>
                  <td><input class="input mono cell" placeholder={t('ds-value')} aria-label={t('ds-new-value')} /></td>
                  <td></td>
                </tr>
              </tbody>
            </Table>
          </div>
          <p class="cap dnote">{t('ds-kv-note')}</p>
        </section>
      </div>

      <div class="grid two">
        <section class="plain-sec">
          {@render heading('ds-grouped', CODE.grouped)}
          <Card>
            <FormRow label={t('ds-verify-tls')} hint={t('ds-verify-tls-hint')}><Switch bind:checked={tls} label={t('ds-verify-tls')} /></FormRow>
            <FormRow label={t('ds-proxy')}
              ><span class="select"
                ><select bind:value={proxy} aria-label={t('ds-proxy')}>{#each PROXIES as k (k)}<option value={k}>{t(k)}</option>{/each}</select
                >{@render updown()}</span
              ></FormRow
            >
            <FormRow label={t('ds-timeout')}
              ><input class="input mono ms" bind:value={zero} aria-label={t('ds-timeout')} /><span class="cap">{t('ds-ms')}</span></FormRow
            >
          </Card>
          <p class="cap dnote">{t('ds-grouped-note')}</p>
        </section>
        <section class="plain-sec">
          {@render heading('ds-stacked', CODE.stacked)}
          <div class="stacked">
            <label class="field"><span class="lab">{t('ds-env-name')}</span><input class="input" bind:value={envName} /></label>
            <div class="field">
              <span class="lab">{t('ds-color')}</span>
              <span class="swatch-row" role="radiogroup" aria-label={t('ds-color')}>
                {#each ENV_DOTS as dot (dot)}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={color === dot}
                    aria-label={dot}
                    class={['dotc', 'big', dot, color === dot && 'picked']}
                    onclick={() => (color = dot)}
                  ></button>
                {/each}
              </span>
            </div>
            <div class="foot">
              <Button onclick={() => {}}>{t('ds-cancel')}</Button>
              <Button variant="default" onclick={() => (sheet = true)}>{t('ds-create')}</Button>
            </div>
          </div>
          <p class="cap dnote">{t('ds-stacked-note')}</p>
        </section>
      </div>
    </div>

    <div class="page more">
      {@render heading('ds-more', CODE.btn)}
      <div class="box panel line">
        <Button variant="link" onclick={() => {}}>{t('ds-link')}</Button>
        <PopUp bind:value={pop} options={POP} size="sm" aria-label={t('ds-small')} />
        <PopUp bind:value={pop} options={POP} size="lg" aria-label={t('ds-large')} />
        <PopUp value="json" options={POP} disabled aria-label={t('ds-disabled')} />
        <TextField bind:value={large} size="lg" aria-label={t('ds-large')} />
        <span class="nav-demo"><Segmented options={NAV} bind:value={nav} variant="nav" label={t('ds-sections')} /></span>
      </div>
    </div>
  {:else if page === 'components'}
    <div class="page">
      <header class="top">
        <h1>{t('ds-components-title')}</h1>
        <span class="cap lede">{t('ds-components-lede')}</span>
      </header>

      <div class="grid three">
        <section class="plain-sec">
          {@render heading('ds-sidebar-row', CODE.row)}
          <div class="side-demo">
            <div class="sec">{t('ds-collections')}</div>
            <div class="row">
              <svg class="fold" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" aria-hidden="true"
                ><path d="M3 7.5A2.5 2.5 0 0 1 5.5 5H9l2 2h7.5A2.5 2.5 0 0 1 21 9.5v7a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 16.5z"></path></svg
              >{SAMPLE.collection}<span class="dim">{MARK.five}</span>
            </div>
            <div class="row ind1"><MethodBadge method="GET" />{t('ds-row-default')}</div>
            <div class="row ind1 hover"><MethodBadge method="GET" />{t('ds-row-hover')}</div>
            <div class="row ind1 on"><MethodBadge method="POST" />{t('ds-row-selected')}<span class="dim">{MARK.m}</span></div>
            <div class="row ind1 multi"><MethodBadge method="PUT" />{t('ds-row-multi')}</div>
            <div class="row ind1 drop-before"><MethodBadge method="PATCH" />{t('ds-row-drop')}</div>
            <div class="row ind1 dragging"><MethodBadge method="DELETE" />{t('ds-row-dragging')}</div>
            <div class="row ind1 renaming"><MethodBadge method="DELETE" /><input class="input rename" bind:value={rename} aria-label={t('ds-rename')} /></div>
          </div>
        </section>

        <section class="plain-sec">
          {@render heading('ds-tabs-toolbar', CODE.tabs)}
          <div class="frame">
            <header class="tbar">
              <span class="title"><b>{t('ds-toolbar-title')}</b><span>{t('ds-toolbar-subtitle')}</span></span>
              <span class="sp"></span>
              <ToolbarButton icon="search" label={t('ds-search-short')} onclick={() => {}} />
              <ToolbarButton icon="share" label={t('ds-share')} onclick={() => {}} />
            </header>
            <div class="tabs">
              <span class="tab"><span class="meth tmeth m-get">{METH.get}</span><span class="t">{SAMPLE.getTab}</span></span>
              <span class="tab on"
                ><span class="x" aria-label={t('ds-close-tab')}>{MARK.x}</span><span class="meth tmeth m-post">{METH.post}</span><span class="t"
                  >{SAMPLE.postTab}</span
                ><span class="dot"></span></span
              >
              <span class="tab tprev"><span class="t">{t('ds-preview-tab')}</span></span>
            </div>
            <SectionTabs tabs={TABS} bind:active={tab} testid="ds-tabs" label={t('ds-sections')} />
            <div class="frame-note"><span class="cap">{t('ds-tabs-note')}</span></div>
          </div>
        </section>

        <section class="plain-sec">
          {@render heading('ds-badges', CODE.badges)}
          <div class="box panel tight">
            <div class="line t6">
              <Tag>{t('ds-tag-auto')}</Tag><Tag tone="accent">{t('ds-tag-collection')}</Tag><Tag tone="ok">{t('ds-tag-passed')}</Tag><Tag
                tone="warn">{t('ds-tag-secret')}</Tag
              ><Tag tone="err">{t('ds-tag-failed')}</Tag>
            </div>
            <div class="line t14">
              <StatusPill tone="ok">{t('ds-status-ok')}</StatusPill><StatusPill tone="warn">{t('ds-status-warn')}</StatusPill><StatusPill
                tone="err">{t('ds-status-err')}</StatusPill
              >
            </div>
            <div class="line t8">
              <Kbd>{KEYS.sendSpaced}</Kbd><Kbd>{KEYS.copy}</Kbd><Kbd>{KEYS.esc}</Kbd><span class="cap">{t('ds-kbd-note')}</span>
            </div>
            <div class="line t8">
              <span class="var">{SAMPLE.baseVar}</span><span class="var bad">{SAMPLE.traceVar}</span><span class="cap">{t('ds-var-note')}</span>
            </div>
          </div>
        </section>

        <section class="plain-sec span2">
          <div class="head"><h2 class="h2">{t('ds-table')}</h2><span class="mono cap">{t('ds-table-note')}</span></div>
          <div class="frame">
            <Table>
              <thead
                ><tr
                  ><th class="cc"></th><th class="c-head">{t('ds-col-header')}</th><th>{t('ds-col-value')}</th><th class="c-origin"
                    >{t('ds-col-origin')}</th
                  ></tr
                ></thead
              >
              <tbody>
                {#each HDRS as h, i (h.k)}
                  <tr class={{ on: h.on }}
                    ><td class="cc"><Check bind:checked={rows[i]} label={t('ds-enable', { name: h.k })} /></td><td class={['mono', h.off && 'dim']}
                      >{h.k}</td
                    ><td class={['mono', h.off && 'dim']}>{h.v}</td
                    >{#if h.tag}<td><Tag tone="accent">{t(h.origin)}</Tag></td>{:else}<td class="dim">{t(h.origin)}</td>{/if}</tr
                  >
                {/each}
              </tbody>
            </Table>
          </div>
        </section>

        <section class="plain-sec">
          {@render heading('ds-menu', CODE.menu)}
          <div class="menu static full-menu" role="listbox" aria-label={t('ds-context-menu')}>
            <div class="mi" role="option" aria-selected="false">{t('ds-menu-open')}</div>
            <div class="mi" role="option" aria-selected="false">{t('ds-rename')}<span class="kbd">{KEYS.rename}</span></div>
            <div class="mi on" role="option" aria-selected="true">{t('ds-menu-duplicate')}<span class="kbd">{KEYS.dup}</span></div>
            <div class="mi" role="option" aria-selected="false">{t('ds-menu-curl')}<span class="kbd">{KEYS.curl}</span></div>
            <div class="msep"></div>
            <div class="mi off" role="option" aria-selected="false" aria-disabled="true">{t('ds-menu-run')}</div>
            <div class="mi danger-mi" role="option" aria-selected="false">{t('ds-menu-trash')}<span class="kbd">{KEYS.trash}</span></div>
          </div>
        </section>

        <section class="plain-sec">
          {@render heading('ds-sheet', CODE.sheet)}
          <div class="sheet-demo">
            <div class="sheet-head">
              <span class="stack"><b class="sheet-ttl">{t('ds-sheet-title')}</b><span class="cap">{t('ds-sheet-hint')}</span></span>
            </div>
            <div class="sheet-body">
              <label class="field"><span class="lab">{t('ds-name')}</span><input class="input" placeholder={SAMPLE.staging} /></label>
            </div>
            <div class="sheet-foot">
              <Button onclick={() => {}}>{t('ds-cancel')}</Button>
              <Button variant="default" onclick={() => (sheet = true)}>{t('ds-create')}</Button>
            </div>
          </div>
        </section>
        <section class="plain-sec">
          {@render heading('ds-alert', CODE.alert)}
          <div class="alert alert-demo">
            <span class="app-icon" role="img" aria-label={t('ds-foundations-title')}>{@render glyph()}</span>
            <b class="alert-ttl">{t('ds-alert-title')}</b>
            <span class="alert-msg">{t('ds-alert-message')}</span>
            <div class="alert-acts">
              <Button size="lg" variant="default" onclick={() => (alert = true)}>{t('ds-menu-trash')}</Button>
              <Button size="lg" onclick={() => {}}>{t('ds-cancel')}</Button>
            </div>
          </div>
        </section>
        <section class="plain-sec">
          {@render heading('ds-toast-empty', CODE.toast)}
          <div class="toast static"><span class="ic ok" aria-hidden="true">{MARK.check}</span><span>{t('ds-toast-copied')}</span></div>
          <div class="toast static">
            <span class="ic muted" aria-hidden="true">{MARK.undo}</span><span>{t('ds-toast-trashed')}</span><Button size="sm" onclick={() => {}}
              >{t('ds-undo')}</Button
            >
          </div>
          <div class="box panel empty-box">
            <Empty
              ><svg class="glyph" viewBox="0 0 24 24" fill="none" stroke="currentColor" aria-hidden="true"
                ><path d="M3.5 12l16-7.5-5.5 16-2.8-6.2z"></path></svg
              ><b>{t('ds-empty-title')}</b><span>{t('ds-empty-press')} <Kbd>{KEYS.sendSpaced}</Kbd> {t('ds-empty-send')}</span></Empty
            >
          </div>
        </section>
      </div>
    </div>

    <div class="page more">
      {@render heading('ds-more', CODE.toast)}
      <div class="grid three">
        <div class="box panel empty-box">
          <Empty tone="error"
            ><b>{t('ds-empty-error')}</b>{#snippet action()}<Button onclick={() => {}}>{t('ds-empty-retry')}</Button>{/snippet}</Empty
          >
        </div>
        <div class="box panel empty-box"><Empty side><b>{t('ds-empty-side')}</b></Empty></div>
        <div class="box panel line">
          <Button onclick={() => (sheet = true)}>{t('ds-open-sheet')}</Button>
          <Button onclick={() => (alert = true)}>{t('ds-open-alert')}</Button>
        </div>
        <div class="box panel frame">
          <Toolbar title={t('ds-toolbar-title')} subtitle={t('ds-toolbar-subtitle')} label={t('ds-toolbar-actions')}>
            <ToolbarButton icon="search" label={t('ds-search-short')} onclick={() => {}} />
            <ToolbarButton icon="share" label={t('ds-share')} onclick={() => {}} />
          </Toolbar>
        </div>
      </div>
    </div>
  {:else}
    <div class="page found">
      <header class="brand">
        <span class="app-icon big" role="img" aria-label={t('ds-foundations-title')}>{@render glyph()}</span>
        <div class="stack g2">
          <h1 class="h-large">{t('ds-foundations-title')}</h1>
          <span class="sub">{t('ds-foundations-lede')}</span>
        </div>
      </header>

      <section class="fsec">
        <h2 class="h2 big">{t('ds-surfaces')}</h2>
        <p class="cap dnote n12">{t('ds-surfaces-note')}</p>
        <div class="grid six">
          {#each SURFACES as s (s.token)}
            <div class="box panel clip">
              <div class="sw" style:background="var({s.token})"></div>
              <div class="sw-meta">
                <b>{t(s.key)}</b>
                <span class="mono tok">{s.token}</span>
                <span class="mono hex">{s.hex || t('ds-sf-vibrancy')}</span>
              </div>
            </div>
          {/each}
        </div>
        <div class="grid four">
          {#each TEXTS as x (x.token)}
            <div class="box panel text-card">
              <span class={['text-sample', x.cls, x.strong && 'strong']}>{t(x.key)}</span>
              <span class="mono tok">{x.spec}</span>
            </div>
          {/each}
        </div>
      </section>

      <section class="grid halves">
        <div class="fcol">
          <h2 class="h2 big">{t('ds-accent')}</h2>
          <p class="cap dnote n12">{t('ds-accent-note')}</p>
          <div class="chips">
            {#each ACCENTS as a (a.token)}
              <div class={['chip', a.on && 'on']} style:background="var({a.token})">
                <b>{a.key === 'accent' ? a.key : t(a.key)}</b>{#if a.spec}<span class="mono hexw">{a.spec}</span>{/if}
              </div>
            {/each}
            <div class="chip focus"><b>{t('ds-accent-focus')}</b></div>
          </div>
        </div>
        <div class="fcol">
          <h2 class="h2 big">{t('ds-status')}</h2>
          <p class="cap dnote n12">{t('ds-status-note')}</p>
          <div class="chips">
            {#each STATUSES as s (s.tone)}
              <div class={['status-chip', s.tone]}>
                <StatusPill tone={s.tone}>{t(s.key)}</StatusPill><span class="mono hex2">{s.token}</span>
              </div>
            {/each}
          </div>
        </div>
      </section>

      <section class="grid thirds">
        <div class="fcol">
          <h2 class="h2 big">{t('ds-methods')}</h2>
          <p class="cap dnote n12">{t('ds-methods-note')}</p>
          <div class="box panel list">
            {#each METHODS as m (m.token)}
              <div class="row static">
                {#if m.cls}<span class={['meth', m.cls]}>{m.method}</span>{:else}<MethodBadge method={m.method} />{/if}{t(m.key)}<span
                  class="dim mono">{m.token}</span
                >
              </div>
            {/each}
          </div>
        </div>
        <div class="fcol">
          <h2 class="h2 big">{t('ds-code')}</h2>
          <div class="box panel code code-box">
            {#each { length: CODE_LINES } as _, i (i)}
              <div class="cl">
                <span class="no">{i + 1}</span><span
                  >{#if i === 0}{'{'}{:else if i === 1}{INDENT}<span class="k">{JSON_SAMPLE.name}</span>: <span class="s"
                      >{JSON_SAMPLE.sendrook}</span
                    >,{:else if i === 2}{INDENT}<span class="k">{JSON_SAMPLE.count}</span>: <span class="n">{JSON_SAMPLE.n}</span
                    >,{:else if i === 3}{INDENT}<span class="k">{JSON_SAMPLE.active}</span>: <span class="b">{JSON_SAMPLE.yes}</span
                    >,{:else if i === 4}{INDENT}<span class="k">{JSON_SAMPLE.owner}</span>: <span class="var">{SAMPLE.userVar}</span
                    >,{:else if i === 5}{INDENT}<span class="k">{JSON_SAMPLE.trace}</span>: <span class="var bad">{SAMPLE.traceVar}</span
                    >{INDENT}<span class="c">{t('ds-code-undefined')}</span>{:else}{'}'}{/if}</span
                >
              </div>
            {/each}
          </div>
          <span class="cap mono">{CODE.code}</span>
        </div>
        <div class="fcol">
          <h2 class="h2 big">{t('ds-environments')}</h2>
          <div class="box panel list">
            {#each ENVIRONMENTS as e (e.token)}
              <div class="row static"><span class={['dotc', e.dot]} aria-hidden="true"></span>{t(e.key)}<span class="dim mono">{e.token}</span></div>
            {/each}
          </div>
          <p class="cap dnote n12">{t('ds-env-note')}</p>
        </div>
      </section>

      <section class="grid type-grid">
        <div class="fcol">
          <h2 class="h2 big">{t('ds-type')}</h2>
          <div class="box panel">
            {#each TYPE as x (x.key)}
              <div class="frow"><span class={['ts', x.cls, x.cls === 'mono' && 'mono']}>{t(x.key)}</span><span class="mono cap">{t(`${x.key}-spec`)}</span></div>
            {/each}
          </div>
        </div>
        <div class="fcol">
          <h2 class="h2 big">{t('ds-space')}</h2>
          <div class="box panel spaces">
            {#each SPACES as s (s.name)}
              <div class="space"><span class="mono cap sname">{s.name}</span><span class="sbar" style:inline-size="calc(var({s.name}) * 4)"></span><span
                  class="mono cap">{s.px}</span
                ></div>
            {/each}
          </div>
          <div class="chips">
            {#each RADII as r (r.key)}
              <div class="cap radius" style:border-radius={r.radius} style:box-shadow={r.shadow}>{t(r.key)}</div>
            {/each}
          </div>
          <div class="box tiles-box">
            <b class="b12">{t('ds-tiles')}</b>
            <div class="tiles">
              {#each TILES as x (x.key)}
                <div class="tile-item"><IconTile name={x.icon} color={x.color} /><span class="cap">{t(x.key)}</span></div>
              {/each}
            </div>
            <span class="cap">{t('ds-tiles-note')}</span>
          </div>
          <div class="box tiles-box">
            <b class="b12">{t('ds-icons')}</b>
            <div class="icon-grid">
              {#each ICONS as [key, name] (key)}
                <span class="icon-name"><span>{t(key)}</span><span class="mono cap">{name}</span></span>
              {/each}
            </div>
            <span class="cap">{t('ds-icons-note')}</span>
          </div>
          <div class="box panel">
            {#each SPECS as [label, spec] (label)}
              <FormRow label={t(label)}><span class="mono cap">{t(spec)}</span></FormRow>
            {/each}
          </div>
        </div>
      </section>
    </div>
  {/if}
</main>

{#if sheet}
  <Sheet titleKey="ds-sheet-title" width="sm" testid="ds-sheet" onclose={() => (sheet = false)}>
    <FormRow label={t('ds-name')} id="ds-sheet-name"><TextField value="" aria-labelledby="ds-sheet-name" /></FormRow>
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
      { labelKey: 'ds-menu-trash', variant: 'default', testid: 'ds-alert-confirm', run: () => (alert = false) },
      { labelKey: 'ds-cancel', variant: 'normal', testid: 'ds-alert-cancel', run: () => (alert = false) },
    ]}
  />
{/if}

<style>
  .ds {
    min-block-size: 100vh;
    background: var(--bg-2);
    color: var(--fg);
    line-height: var(--lh-normal);
  }
  /* The app shell styles bare inputs; the kit classes below draw their own field. */
  .page {
    max-inline-size: calc(var(--s8) * 40);
    margin: 0 auto;
    padding: calc(var(--s1) * 10) calc(var(--s1) * 14) calc(var(--s8) * 2);
    display: flex;
    flex-direction: column;
    gap: var(--s6);
  }
  .page.found {
    padding-block-start: calc(var(--s1) * 12);
    gap: calc(var(--s1) * 10);
  }
  .page.more {
    padding-block-start: 0;
  }
  .top {
    display: flex;
    align-items: baseline;
    gap: var(--s3);
  }
  h1 {
    margin: 0;
    font-size: var(--fs-title1);
    line-height: var(--lh-caption);
    font-weight: var(--fw-semibold);
    letter-spacing: var(--ls-display);
  }
  .lede {
    font-size: var(--fs-mono);
    line-height: var(--lh-snug);
  }
  .grid {
    display: grid;
    gap: var(--s5);
    align-items: start;
  }
  .two {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .three {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: var(--s2);
  }
  .ds .panel {
    background: var(--bg);
  }
  section.panel {
    padding: calc(var(--s1) * 4.5) var(--s5);
    display: flex;
    flex-direction: column;
    gap: calc(var(--s1) * 3.5);
  }
  .plain-sec {
    display: flex;
    flex-direction: column;
    gap: calc(var(--s1) * 2.5);
    min-width: 0;
  }
  .span2 {
    grid-column: span 2;
  }
  .dnote {
    margin: 0;
  }
  .grow {
    flex: 1;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: calc(var(--s1) * 2.5);
  }
  .line.wide {
    gap: var(--s4);
    align-items: flex-start;
  }
  .line.wider {
    gap: var(--s6);
  }
  .line.t6 {
    gap: var(--s15);
  }
  .line.t8 {
    gap: var(--s2);
  }
  .line.t14 {
    gap: calc(var(--s1) * 3.5);
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: calc(var(--s1) * 3.5) var(--s4);
  }
  .span {
    grid-column: 1 / -1;
  }
  .secret {
    padding-inline-end: calc(var(--s05) * 1.5);
  }
  .secret input {
    flex: 1;
    min-width: 0;
  }
  .reveal {
    inline-size: calc(var(--s1) * 5.5);
    block-size: calc(var(--s1) * 5.5);
  }
  .area {
    block-size: calc(var(--s8) * 2);
    resize: vertical;
  }
  .env-pop {
    min-inline-size: calc(var(--s1) * 42.5);
  }
  .open-menu {
    inline-size: calc(var(--s1) * 57.5);
  }
  .cols3 {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--s4);
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: calc(var(--s1) * 2.5);
  }
  .stack {
    display: flex;
    flex-direction: column;
  }
  .col :global(label.check:has(.stack)) {
    align-items: flex-start;
  }
  .col :global(label.check:has(.stack) input) {
    margin-block-start: var(--s05);
  }
  .stack small {
    font-size: var(--fs-small);
    color: var(--fg-2);
  }
  .searches > :global(*) {
    inline-size: calc(var(--s1) * 55);
  }
  .iter {
    inline-size: calc(var(--s1) * 14);
    text-align: end;
  }
  .kv {
    border-radius: var(--r-sm);
    overflow: hidden;
    box-shadow: 0 0 0 var(--hairline) var(--sep);
  }
  .rm {
    inline-size: calc(var(--s1) * 8.5);
  }
  .ds .kv .cell {
    inline-size: 100%;
    block-size: var(--h-sm);
    box-shadow: none;
    background: transparent;
    padding: 0;
  }
  .rm-btn {
    inline-size: var(--s5);
    block-size: var(--s5);
  }
  .ms {
    inline-size: calc(var(--s1) * 20);
    text-align: end;
  }
  .stacked {
    padding: var(--s4);
    border-radius: var(--r-xl);
    background: var(--bg-sheet);
    box-shadow: var(--sh-1);
    display: flex;
    flex-direction: column;
    gap: var(--s3);
  }
  .swatch-row {
    display: flex;
    gap: var(--s2);
  }
  .dotc.big {
    inline-size: calc(var(--s1) * 4.5);
    block-size: calc(var(--s1) * 4.5);
  }
  .dotc.picked {
    outline: var(--s05) solid currentColor;
    outline-offset: var(--s05);
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    gap: var(--s2);
    margin-block-start: var(--s1);
  }
  .more .line {
    padding: var(--s4) var(--s5);
  }
  .nav-demo {
    inline-size: calc(var(--s8) * 9);
  }
  .empty-box {
    min-block-size: calc(var(--s1) * 37.5);
    display: flex;
  }

  /* Components */
  .side-demo {
    padding: var(--s2);
    border-radius: var(--r-lg);
    background: var(--bg-sidebar);
    box-shadow: var(--sh-1);
  }
  .side-demo .sec {
    padding-block-start: var(--s1);
  }
  .row.hover {
    background: var(--fill-1);
  }
  .row.renaming {
    background: var(--bg);
  }
  .rename {
    block-size: var(--h-sm);
    flex: 1;
    box-shadow:
      inset 0 0 0 var(--hairline) var(--accent),
      0 0 0 calc(var(--s1) * 0.75) var(--focus);
  }
  .frame {
    border-radius: var(--r-lg);
    overflow: hidden;
    box-shadow: var(--sh-1);
    background: var(--bg);
  }
  .frame > :global(.tbar) {
    block-size: var(--h-pane);
  }
  .tmeth {
    inline-size: auto;
  }
  .tprev {
    font-style: italic;
  }
  .frame-note {
    padding: var(--s3);
    display: flex;
    gap: var(--s2);
    align-items: center;
  }
  .tight {
    padding: calc(var(--s1) * 3.5);
    display: flex;
    flex-direction: column;
    gap: var(--s3);
  }
  .c-head {
    inline-size: 30%;
  }
  .c-origin {
    inline-size: calc(var(--s1) * 30);
  }
  .full-menu {
    inline-size: 100%;
  }
  .danger-mi {
    color: var(--err);
  }
  .sheet-demo {
    border-radius: var(--r-xl);
    background: var(--bg-sheet);
    box-shadow: var(--sh-modal);
    overflow: hidden;
  }
  .sheet-ttl,
  .alert-ttl {
    font-size: var(--fs-chrome);
  }
  .alert-demo {
    animation: none;
    inline-size: 100%;
  }
  .alert-msg {
    font-size: var(--fs-small);
    line-height: var(--lh-relaxed);
  }
  .alert-acts {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    inline-size: 100%;
  }
  .app-icon {
    inline-size: calc(var(--s1) * 12);
    block-size: calc(var(--s1) * 12);
    border-radius: var(--r-xl);
    background: var(--fg);
    display: flex;
    align-items: center;
    justify-content: center;
    flex: none;
    box-shadow: var(--sh-pop);
  }
  .app-icon :global(svg) {
    inline-size: calc(var(--s1) * 6.5);
    block-size: calc(var(--s1) * 6.5);
    fill: var(--tile-blue);
  }
  .app-icon.big {
    inline-size: calc(var(--s1) * 14);
    block-size: calc(var(--s1) * 14);
  }
  .app-icon.big :global(svg) {
    inline-size: calc(var(--s1) * 7.5);
    block-size: calc(var(--s1) * 7.5);
  }
  .ic.ok {
    background: var(--ok);
  }
  .ic.muted {
    background: var(--fg-2);
  }

  /* Foundations */
  .brand {
    display: flex;
    align-items: center;
    gap: var(--s4);
  }
  .g2 {
    gap: var(--s05);
  }
  .h-large {
    font-size: var(--fs-large-title);
    font-weight: var(--fw-bold);
    line-height: var(--lh-large-title);
  }
  .sub {
    color: var(--fg-2);
  }
  .fsec,
  .fcol {
    display: flex;
    flex-direction: column;
    gap: var(--s3);
    min-width: 0;
  }
  .ds .h2 {
    letter-spacing: var(--ls-tight);
  }
  .ds .h2.big {
    font-size: var(--fs-title2);
    letter-spacing: var(--ls-tight);
  }
  .n12 {
    font-size: var(--fs-mono);
    line-height: var(--lh-callout);
  }
  .six {
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: var(--s3);
  }
  .four {
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--s3);
  }
  .halves {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: var(--s8);
  }
  .thirds {
    grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr) minmax(0, 0.8fr);
    gap: var(--s8);
  }
  .type-grid {
    grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr);
    gap: var(--s8);
  }
  .clip {
    overflow: hidden;
  }
  .sw {
    block-size: calc(var(--s1) * 14);
    border-block-end: var(--hairline) solid var(--sep);
  }
  .sw-meta {
    padding: var(--s2) calc(var(--s1) * 2.5);
    display: flex;
    flex-direction: column;
    gap: var(--s05);
  }
  .sw-meta b {
    font-size: var(--fs-mono);
    font-weight: var(--fw-semibold);
  }
  .tok {
    font-size: var(--fs-small);
    color: var(--fg-2);
  }
  .hex {
    font-size: var(--fs-micro);
    color: var(--fg-3);
  }
  .text-card {
    padding: calc(var(--s1) * 3.5);
    display: flex;
    flex-direction: column;
    gap: var(--s15);
  }
  .text-sample {
    font-size: var(--fs-title);
  }
  .text-sample.strong {
    font-weight: var(--fw-semibold);
  }
  .text-sample.fg1 {
    color: var(--fg);
  }
  .text-sample.fg2 {
    color: var(--fg-2);
  }
  .text-sample.fg3 {
    color: var(--fg-3);
  }
  .text-sample.fgph {
    color: var(--fg-ph);
  }
  .chips {
    display: flex;
    gap: calc(var(--s1) * 2.5);
  }
  .chip {
    flex: 1;
    block-size: calc(var(--s8) * 2);
    border-radius: var(--r-md);
    padding: var(--s2) calc(var(--s1) * 2.5);
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    color: var(--link);
  }
  .chip.on {
    color: var(--fg-on-accent);
  }
  .chip.focus {
    background: var(--bg);
    color: var(--fg);
    box-shadow: 0 0 0 calc(var(--s1) * 0.75) var(--focus);
  }
  .chip b {
    font-size: var(--fs-mono);
  }
  .hexw {
    font-size: var(--fs-micro);
    opacity: 0.9;
  }
  .status-chip {
    flex: 1;
    border-radius: var(--r-md);
    padding: calc(var(--s1) * 2.5);
    display: flex;
    flex-direction: column;
    gap: var(--s15);
  }
  .status-chip.ok {
    background: var(--ok-soft);
  }
  .status-chip.warn {
    background: var(--warn-soft);
  }
  .status-chip.err {
    background: var(--err-soft);
  }
  .hex2 {
    font-size: var(--fs-micro);
    color: var(--fg-2);
  }
  .list {
    padding: var(--s15);
  }
  .row.static {
    pointer-events: none;
  }
  .code-box {
    padding: calc(var(--s1) * 2.5) 0;
  }
  .ts {
    flex: 1;
  }
  .ts.large {
    font-size: var(--fs-large-title);
    font-weight: var(--fw-bold);
    line-height: var(--lh-large-title);
    letter-spacing: var(--ls-display);
  }
  .ts.title1 {
    font-size: var(--fs-title1);
    font-weight: var(--fw-semibold);
    line-height: var(--lh-caption);
    letter-spacing: var(--ls-title);
  }
  .ts.title2 {
    font-size: var(--fs-title2);
    font-weight: var(--fw-semibold);
    line-height: var(--lh-title2);
  }
  .ts.title3 {
    font-size: var(--fs-title);
    font-weight: var(--fw-semibold);
    line-height: var(--lh-callout);
  }
  .ts.body {
    line-height: var(--lh-body);
  }
  .ts.callout {
    font-size: var(--fs-mono);
    line-height: var(--lh-callout);
  }
  .ts.caption {
    font-size: var(--fs-small);
    line-height: var(--lh-caption);
    color: var(--fg-2);
  }
  .spaces {
    padding: calc(var(--s1) * 3.5);
    display: flex;
    flex-direction: column;
    gap: var(--s2);
  }
  .space {
    display: flex;
    align-items: center;
    gap: calc(var(--s1) * 2.5);
    min-block-size: calc(var(--s1) * 3.5);
  }
  .sname {
    inline-size: calc(var(--s1) * 14);
  }
  .sbar {
    block-size: var(--s2);
    border-radius: var(--r-xs);
    background: var(--accent-tint);
  }
  .radius {
    flex: 1;
    block-size: calc(var(--s1) * 14);
    background: var(--bg);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .tiles-box {
    padding: calc(var(--s1) * 3.5);
    display: flex;
    flex-direction: column;
    gap: calc(var(--s1) * 2.5);
  }
  .b12 {
    font-size: var(--fs-mono);
  }
  .tiles {
    display: flex;
    flex-wrap: wrap;
    gap: calc(var(--s1) * 2.5) calc(var(--s1) * 5.5);
  }
  .tile-item {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }
  .icon-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--s15) calc(var(--s1) * 5.5);
  }
  .icon-name {
    display: flex;
    justify-content: space-between;
    gap: var(--s2);
    font-size: var(--fs-detail);
  }
</style>
