<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import { untrack } from 'svelte';
  import type { Assertion, AssertOp, AssertTarget } from '../../bindings';
  import { t } from '../../i18n';
  import { errorInfo, ipc } from '../../ipc';
  import { notify } from '../../stores/notify';
  import Button from '../../ui/Button.svelte';
  import Icon from '../../ui/Icon.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Table from '../../ui/Table.svelte';

  // A request's no-code assertion rows in the key-value table's row style: a toggle and a drag handle,
  // the target with its parameter (header name, JSONPath or a workspace file), the check and the expected
  // value, a remove button and an add row. Every change hands the whole list to `onchange`; the engine
  // keeps the draft.
  let { assertions, onchange }: { assertions: readonly Assertion[]; onchange: (rows: Assertion[]) => void } = $props();

  type Kind = AssertTarget['kind'];

  // The table owns the rows while it lives; its owner remounts it to show rows reloaded from disk.
  let rows = $state<Assertion[]>(untrack(() => assertions.map((r) => ({ ...r }))));
  let dragFrom = $state<number | null>(null);
  let dropAt = $state<{ index: number; after: boolean } | null>(null);

  const KINDS: { value: Kind; key: string }[] = [
    { value: 'status', key: 'assertions-target-status' },
    { value: 'header', key: 'assertions-target-header' },
    { value: 'response_time', key: 'assertions-target-response-time' },
    { value: 'json_path', key: 'assertions-target-json-path' },
    { value: 'schema', key: 'assertions-target-schema' },
    { value: 'openapi', key: 'assertions-target-openapi' },
  ];
  const OPS: AssertOp[] = ['eq', 'ne', 'gt', 'lt', 'contains', 'matches'];
  const kinds = $derived(KINDS.map((k) => ({ value: k.value, label: t(k.key) })));
  const ops = $derived(OPS.map((op) => ({ value: op, label: t(`assertions-op-${op}`) })));
  const valid = $derived([{ value: 'valid', label: t('assertions-op-valid') }]);

  /** A file row (schema, OpenAPI): the check is fixed to "is valid" and there is no expected value. */
  const isFile = (target: AssertTarget) => target.kind === 'schema' || target.kind === 'openapi';

  /** The parameter text of a target, or null when its kind takes none. */
  function param(target: AssertTarget): string | null {
    if (target.kind === 'header') return target.name;
    if (target.kind === 'json_path' || target.kind === 'schema' || target.kind === 'openapi') return target.path;
    return null;
  }

  function targetOf(kind: Kind, text: string): AssertTarget {
    if (kind === 'header') return { kind, name: text };
    if (kind === 'json_path' || kind === 'schema' || kind === 'openapi') return { kind, path: text };
    return { kind };
  }

  function send(next: Assertion[]) {
    rows = next;
    onchange(next.map((r) => ({ ...r })));
  }

  function update(index: number, patch: Partial<Assertion>) {
    send(rows.map((r, i) => (i === index ? ({ ...r, ...patch } as Assertion) : r)));
  }

  /** A new kind keeps the file path between schema and OpenAPI, else starts its parameter empty. */
  function setKind(index: number, kind: Kind) {
    const old = rows[index].target;
    const target = targetOf(kind, isFile(old) && (kind === 'schema' || kind === 'openapi') ? (param(old) ?? '') : '');
    update(index, isFile(target) ? { target, expected: '' } : { target });
  }

  function move(from: number, to: number) {
    if (from === to || to < 0 || to >= rows.length) return;
    const next = [...rows];
    const [row] = next.splice(from, 1);
    next.splice(to, 0, row);
    send(next);
  }

  async function choose(index: number) {
    const abs = await open({
      multiple: false,
      directory: false,
      title: t('assertions-choose-title'),
      filters: [{ name: t('assertions-param-file'), extensions: ['json', 'yaml', 'yml'] }],
    });
    if (typeof abs !== 'string') return;
    try {
      const path = await ipc.call('workspace_relative_path', { path: abs });
      update(index, { target: targetOf(rows[index].target.kind, path) });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  function onDragStart(e: DragEvent, index: number) {
    dragFrom = index;
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = 'move';
      e.dataTransfer.setData('text/plain', String(index));
      const row = (e.currentTarget as HTMLElement).closest<HTMLElement>('tr');
      if (row) e.dataTransfer.setDragImage?.(row, 12, 12);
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
    move(dragFrom, to);
    dragFrom = null;
    dropAt = null;
  }

  function onDragEnd() {
    dragFrom = null;
    dropAt = null;
  }

  function onHandleKey(e: KeyboardEvent, index: number) {
    if (!e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return;
    e.preventDefault();
    move(index, index + (e.key === 'ArrowUp' ? -1 : 1));
  }
</script>

<section class="assertions">
  <div class="sec">{t('assertions-title')}</div>
  <Table testid="assertions-table" aria-label={t('assertions-label')}>
    <colgroup><col class="cc" /><col /><col class="third" /><col class="third" /></colgroup>
    <thead>
      <tr>
        <th class="cc"></th>
        <th>{t('assertions-col-target')}</th>
        <th>{t('assertions-col-check')}</th>
        <th>{t('assertions-col-expected')}</th>
      </tr>
    </thead>
    <tbody>
      {#each rows as r, index (index)}
        {@const n = index + 1}
        {@const text = param(r.target)}
        {@const file = isFile(r.target)}
        <tr
          data-testid="assertion-row"
          class:off={r.enabled === false}
          class:dragging={dragFrom === index}
          class:drop-before={dropAt?.index === index && !dropAt.after && dragFrom !== null}
          class:drop-after={dropAt?.index === index && dropAt.after && dragFrom !== null}
          ondragover={(e) => onDragOver(e, index)}
          ondrop={(e) => onDrop(e, index)}
        >
          <td class="cc">
            <button
              type="button"
              class="ib handle"
              draggable="true"
              aria-label={t('assertions-drag', { n })}
              title={t('assertions-drag', { n })}
              ondragstart={(e) => onDragStart(e, index)}
              ondragend={onDragEnd}
              onkeydown={(e) => onHandleKey(e, index)}
            >
              <Icon name="grip-vertical" size={13} />
            </button>
            <input
              type="checkbox"
              data-testid="assertion-toggle"
              checked={r.enabled ?? true}
              aria-label={t('assertions-enabled', { n })}
              onchange={(e) => update(index, { enabled: e.currentTarget.checked })}
            />
          </td>
          <td>
            <span class="target">
              <PopUp
                testid="assertion-target"
                plain
                size="sm"
                aria-label={t('assertions-target-label', { n })}
                value={r.target.kind}
                options={kinds}
                onchange={(kind) => setKind(index, kind)}
              />
              {#if text !== null}
                <input
                  class="cell mono"
                  data-testid="assertion-param"
                  value={text}
                  title={text || undefined}
                  placeholder={t(
                    r.target.kind === 'header'
                      ? 'assertions-param-header'
                      : file
                        ? 'assertions-param-file'
                        : 'assertions-param-json-path',
                  )}
                  aria-label={t('assertions-param-label', { n })}
                  spellcheck="false"
                  autocomplete="off"
                  onchange={(e) => update(index, { target: targetOf(r.target.kind, e.currentTarget.value) })}
                />
              {/if}
              {#if file}
                <Button size="sm" testid="assertion-choose-file" onclick={() => choose(index)}>{t('assertions-choose')}</Button>
              {/if}
            </span>
          </td>
          <td class="mono">
            {#if file}
              <PopUp testid="assertion-op" plain size="sm" disabled aria-label={t('assertions-check-label', { n })} value="valid" options={valid} />
            {:else}
              <PopUp
                testid="assertion-op"
                plain
                size="sm"
                aria-label={t('assertions-check-label', { n })}
                value={r.op}
                options={ops}
                onchange={(op) => update(index, { op })}
              />
            {/if}
          </td>
          <td class="mono last">
            <span class="expected">
              <input
                class="cell"
                class:sized={r.target.kind === 'response_time'}
                data-testid="assertion-expected"
                value={file ? '' : r.expected}
                disabled={file}
                title={(!file && r.expected) || undefined}
                aria-label={t('assertions-expected-label', { n })}
                spellcheck="false"
                autocomplete="off"
                onchange={(e) => update(index, { expected: e.currentTarget.value })}
              />
              {#if r.target.kind === 'response_time'}<span class="unit">{t('assertions-unit-ms')}</span>{/if}
            </span>
            <button
              type="button"
              class="ib remove"
              data-testid="assertion-delete"
              aria-label={t('assertions-remove', { n })}
              title={t('assertions-remove', { n })}
              onclick={() => send(rows.filter((_, i) => i !== index))}
            >
              <Icon name="x" size={12} />
            </button>
          </td>
        </tr>
      {/each}
    </tbody>
    <tbody>
      <tr class="add-row">
        <td class="cc"><span class="add-mark" aria-hidden="true"><Icon name="plus" size={12} /></span></td>
        <td colspan="3">
          <button
            type="button"
            class="add"
            data-testid="assertion-add"
            onclick={() => send([...rows, { target: { kind: 'status' }, op: 'eq', expected: '', enabled: true }])}
          >
            {t('assertions-add')}
          </button>
        </td>
      </tr>
    </tbody>
  </Table>
</section>

<style>
  /* Shares the panel height with the script editor; a long list scrolls inside it. */
  .assertions {
    display: flex;
    flex-direction: column;
    flex: 0 1 auto;
    min-block-size: 0;
    overflow-y: auto;
  }
  /* The mockup's heading sits close to the editor above and the table below. */
  .assertions > .sec {
    padding-block: calc(var(--s1) * 1.5) var(--s1);
  }
  col.cc {
    inline-size: calc(var(--s1) * 7);
  }
  /* Check and Expected start at the thirds of the table, as the mockup's three columns do. */
  col.third {
    inline-size: 33.333%;
  }
  td.cc,
  td.last {
    position: relative;
  }
  .target,
  .expected {
    display: flex;
    align-items: center;
    gap: var(--s1);
    min-inline-size: 0;
  }
  .unit {
    flex: none;
    color: var(--fg-2);
  }
  /* Cells read as plain table text; the field shows only on hover and focus. */
  input.cell {
    flex: 1;
    inline-size: 100%;
    min-inline-size: 0;
    padding: 0;
    border: 0;
    border-radius: var(--r-xs);
    background: transparent;
    color: inherit;
    font: inherit;
    text-overflow: ellipsis;
  }
  /* A value with a unit after it is as wide as its text, so the unit follows it. */
  input.cell.sized {
    flex: 0 1 auto;
    inline-size: auto;
    field-sizing: content;
    min-inline-size: var(--s2);
  }
  input.cell::placeholder {
    color: var(--fg-ph);
  }
  input.cell:hover:not(:disabled) {
    background: var(--fill-1);
  }
  input.cell:focus-visible {
    background: var(--bg);
    color: var(--fg);
    outline-offset: 0;
  }
  input.cell:disabled {
    background: transparent;
  }
  input[type='checkbox'] {
    margin: 0;
    accent-color: var(--accent);
  }
  tr.off input.cell {
    color: var(--fg-2);
    text-decoration: line-through;
  }
  .ib {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    inline-size: var(--s5);
    block-size: var(--s5);
    padding: 0;
    border: 0;
    border-radius: var(--r-xs);
    background: transparent;
    color: var(--fg-2);
  }
  .ib:hover {
    background: var(--fill-1);
    color: var(--fg);
  }
  /* The drag handle and the remove button show on hover at the row's ends, over the cells. */
  .handle {
    position: absolute;
    inset-block-start: 50%;
    inset-inline-start: 0;
    translate: 0 -50%;
    inline-size: var(--s2);
    cursor: grab;
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  .remove {
    position: absolute;
    inset-block-start: 50%;
    inset-inline-end: var(--s1);
    translate: 0 -50%;
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  tr:hover .handle,
  .handle:focus-visible,
  tr:hover .remove,
  .remove:focus-visible {
    opacity: 1;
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
  .add-mark {
    display: inline-flex;
    color: var(--fg-2);
  }
  .add {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--fg-2);
    font: inherit;
    font-family: var(--font);
  }
  .add:hover {
    color: var(--fg);
  }
  @media (hover: none) {
    .handle,
    .remove {
      opacity: 1;
    }
  }
</style>
