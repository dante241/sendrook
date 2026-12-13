<script lang="ts">
  // The runner's setup sidebar: the run order (tick to include, drag a whole row to move it), the
  // drafts notice with Save All, Environment, Iterations, Delay, Data file, Stop on first failure, and
  // the `sendrook run` command that repeats this setup in CI.
  import { open as pickFile } from '@tauri-apps/plugin-dialog';
  import { t } from '../../i18n';
  import { NO_ENV, run, runCiInput, runIsSubset, wholeAtLeast } from '../../stores/run';
  import Button from '../../ui/Button.svelte';
  import Check from '../../ui/Check.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import Icon from '../../ui/Icon.svelte';
  import MethodBadge from '../../ui/MethodBadge.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Switch from '../../ui/Switch.svelte';
  import { ciCommand } from './ci-hint';
  import { requestKindOf, workspace } from '../../stores/workspace';

  const rows = $derived($run.order.map((id) => $run.items.find((i) => i.id === id)!).filter(Boolean));
  const envOptions = $derived([
    ...$run.environments.map((e) => ({ value: e.id, label: e.name })),
    { value: NO_ENV, label: t('runner-env-none') },
  ]);
  const iterationsBad = $derived(wholeAtLeast($run.iterations, 1) === null);
  const delayBad = $derived(wholeAtLeast($run.delay, 0) === null);
  const command = $derived(ciCommand($runCiInput));

  let dragFrom = $state<number | null>(null);
  let dropAt = $state<{ index: number; after: boolean } | null>(null);

  function onDragStart(e: DragEvent, index: number) {
    dragFrom = index;
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = 'move';
      e.dataTransfer.setData('text/plain', String(index));
    }
  }

  function onDragOver(e: DragEvent, index: number) {
    if (dragFrom === null) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    dropAt = { index, after: e.clientY > rect.top + rect.height / 2 };
  }

  function onDrop(e: DragEvent, index: number) {
    if (dragFrom === null) return;
    e.preventDefault();
    const after = dropAt?.index === index ? dropAt.after : false;
    let to = after ? index + 1 : index;
    if (dragFrom < to) to -= 1;
    run.move(dragFrom, to);
    onDragEnd();
  }

  function onDragEnd() {
    dragFrom = null;
    dropAt = null;
  }

  /** Alt+Up / Alt+Down on a row's checkbox moves the row, the keyboard way to reorder. */
  function onRowKey(e: KeyboardEvent, index: number) {
    if (!e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return;
    e.preventDefault();
    run.move(index, index + (e.key === 'ArrowUp' ? -1 : 1));
  }

  async function chooseData() {
    const path = await pickFile({
      multiple: false,
      directory: false,
      title: t('runner-data-pick'),
      filters: [{ name: t('runner-data-filter'), extensions: ['csv', 'json'] }],
    });
    if (typeof path === 'string') await run.loadData(path);
  }
</script>

<div class="setup">
  <section>
    <div class="sec">{t('runner-order-title')}</div>
    {#if $run.dirty.length > 0}
      <div class="notice" data-testid="runner-unsaved-notice" role="status">
        <span class="msg">{t('runner-unsaved-notice', { count: $run.dirty.length })}</span>
        <Button size="sm" testid="runner-save-all" onclick={() => run.saveAll()}>{t('runner-save-all')}</Button>
      </div>
    {/if}
    <div class="order">
      <table class="tbl" data-table data-testid="runner-order">
        <tbody>
          {#each rows as item, index (item.id)}
            {@const included = !$run.excluded.includes(item.id)}
            <tr
              draggable="true"
              title={t('runner-order-drag')}
              data-testid="runner-order-row"
              data-id={item.id}
              data-included={String(included)}
              class:dragging={dragFrom === index}
              class:drop-before={dragFrom !== null && dropAt?.index === index && !dropAt.after}
              class:drop-after={dragFrom !== null && dropAt?.index === index && dropAt.after}
              ondragstart={(e) => onDragStart(e, index)}
              ondragover={(e) => onDragOver(e, index)}
              ondrop={(e) => onDrop(e, index)}
              ondragend={onDragEnd}
            >
              <td class="cc">
                <Check
                  checked={included}
                  label={item.name}
                  testid="runner-order-check"
                  onchange={(e) => run.toggle(item.id, e.currentTarget.checked)}
                  onkeydown={(e) => onRowKey(e, index)}
                />
              </td>
              <td class={[!included && 'dim']}>
                <span class="cell">
                  <MethodBadge method={item.method} kind={requestKindOf($workspace.tree, item.id)} />
                  <span class="txt">{item.name}</span>
                  {#if $run.dirty.includes(item.id)}
                    <span class="dot" data-testid="runner-unsaved-dot" role="img" aria-label={t('runner-unsaved-dot')}></span>
                  {/if}
                </span>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </section>

  <div class="box">
    <FormRow label={t('runner-env')} id="runner-env-label">
      <PopUp
        value={$run.environment}
        options={envOptions}
        testid="runner-env"
        aria-labelledby="runner-env-label"
        onchange={(v) => run.set('environment', v)}
      />
    </FormRow>
    <FormRow label={t('runner-iterations')} id="runner-iterations-label">
      <input
        class={['input', 'mono', 'count', iterationsBad && 'err']}
        inputmode="numeric"
        value={$run.iterations}
        aria-invalid={iterationsBad ? 'true' : undefined}
        title={iterationsBad ? t('runner-iterations-invalid') : undefined}
        data-testid="runner-iterations"
        aria-labelledby="runner-iterations-label"
        oninput={(e) => run.set('iterations', e.currentTarget.value)}
      />
    </FormRow>
    <FormRow label={t('runner-delay')} id="runner-delay-label">
      <input
        class={['input', 'mono', 'count', delayBad && 'err']}
        inputmode="numeric"
        value={$run.delay}
        aria-invalid={delayBad ? 'true' : undefined}
        title={delayBad ? t('runner-delay-invalid') : undefined}
        data-testid="runner-delay"
        aria-labelledby="runner-delay-label"
        oninput={(e) => run.set('delay', e.currentTarget.value)}
      />
      <span class="cap">{t('runner-delay-unit')}</span>
    </FormRow>
    <div class="frow">
      <span class="l data">
        <span>{t('runner-data')}</span>
        {#if $run.data}
          <small class="mono file" data-testid="runner-data-file" title={$run.data.path}
            >{t('runner-data-rows', { name: $run.data.preview.name, rows: $run.data.preview.rows })}</small
          >
        {/if}
      </span>
      {#if $run.data}
        <Button size="sm" variant="icon" title={t('runner-data-clear')} testid="runner-data-clear" onclick={() => run.clearData()}>
          <Icon name="x" size={12} />
        </Button>
      {/if}
      <Button testid="runner-data-choose" onclick={chooseData}>{t('runner-data-choose')}</Button>
    </div>
    <FormRow label={t('runner-stop-on-failure')}>
      <Switch
        checked={$run.stopOnFailure}
        label={t('runner-stop-on-failure')}
        testid="runner-stop-on-failure"
        onchange={(e) => run.set('stopOnFailure', e.currentTarget.checked)}
      />
    </FormRow>
  </div>

  <section>
    <div class="sec">{t('runner-ci-title')}</div>
    <div class="code ci" data-testid="runner-ci">{command}</div>
    {#if $runIsSubset}
      <p class="cap subset" data-testid="runner-ci-subset-note">{t('runner-ci-subset-note')}</p>
    {/if}
  </section>
</div>

<style>
  .setup {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: var(--s3);
    padding: 0 calc(var(--s1) * 3.5) calc(var(--s1) * 3.5);
  }
  .sec {
    padding-inline-start: var(--s05);
  }
  .order {
    border-radius: var(--r-sm);
    overflow: hidden;
    box-shadow: 0 0 0 var(--hairline) var(--sep);
    background: var(--bg);
  }
  .cell {
    display: flex;
    align-items: center;
    gap: var(--s15);
  }
  .txt {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  tr[draggable='true'] {
    cursor: grab;
  }
  tr.dragging {
    opacity: 0.45;
  }
  tr.drop-before td {
    box-shadow: inset 0 var(--s05) 0 var(--accent);
  }
  tr.drop-after td {
    background-image: linear-gradient(to top, var(--accent) var(--s05), transparent var(--s05));
  }
  .dot {
    flex: none;
    inline-size: var(--s15);
    block-size: var(--s15);
    border-radius: var(--r-pill);
    background: var(--fg-2);
    margin-inline-start: auto;
  }
  .notice {
    display: flex;
    align-items: center;
    gap: var(--s2);
    margin-block-end: var(--s2);
    padding: var(--s15) var(--s2);
    border-radius: var(--r-sm);
    background: var(--bg-2);
    box-shadow: inset 0 0 0 var(--hairline) var(--sep);
    font-size: var(--fs-small);
    color: var(--fg);
  }
  .notice .msg {
    flex: 1;
    min-inline-size: 0;
  }
  .count {
    inline-size: calc(var(--s5) * 3);
  }
  /* The file name wraps (as in the mockup) so Choose… stays beside it. */
  .data {
    min-inline-size: 0;
  }
  .file {
    overflow-wrap: anywhere;
  }
  .ci {
    padding: var(--s2) calc(var(--s1) * 2.5);
    border-radius: var(--r-sm);
    background: var(--bg-3);
    color: var(--fg);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: var(--fs-small);
  }
  .subset {
    margin: var(--s15) var(--s05) 0;
  }
</style>
