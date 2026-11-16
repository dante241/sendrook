<script lang="ts">
  import type { ShortcutBinding } from '../../bindings';
  import { COMMAND_IDS, type CommandId } from '../../commands';
  import { t, tCode } from '../../i18n';
  import {
    ariaKeyshortcuts,
    bindingFromEvent,
    bindingLabel,
    effectiveBindings,
    type Overrides,
    validateBinding,
  } from '../../shortcuts';
  import Modal from '../common/Modal.svelte';

  // Shortcut editor (D3): one row per command that has or had a shortcut. Record captures the next
  // combination, Disable saves `[]`, Reset removes the override. Every change goes out as a whole
  // new override map through `onchange`; nothing invalid or conflicting is ever sent.
  let {
    overrides,
    onchange,
    onclose,
  }: { overrides: Overrides; onchange: (next: Overrides) => void; onclose: () => void } = $props();

  const MODIFIERS = new Set(['Shift', 'Control', 'Meta', 'Alt', 'AltGraph', 'OS']);
  const defaults = effectiveBindings({});

  let recording = $state<CommandId | null>(null);
  let error = $state('');

  const effective = $derived(effectiveBindings(overrides));
  const ids = $derived(COMMAND_IDS.filter((id) => (defaults.get(id) ?? []).length > 0 || Object.hasOwn(overrides, id)));

  function commit(id: CommandId, b: ShortcutBinding) {
    recording = null;
    const problem = validateBinding(id, b, overrides);
    if (problem) {
      error = tCode(problem.code, problem.args);
      return;
    }
    error = '';
    onchange({ ...overrides, [id]: [b] });
  }

  function disable(id: CommandId) {
    recording = null;
    error = '';
    onchange({ ...overrides, [id]: [] });
  }

  function reset(id: CommandId) {
    recording = null;
    error = '';
    const { [id]: _removed, ...rest } = overrides;
    onchange(rest);
  }

  // Recording owns the keyboard. Escape is swallowed by the modal first, which calls `close` below.
  $effect(() => {
    const id = recording;
    if (!id) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.isComposing) return;
      e.preventDefault();
      e.stopPropagation();
      // A modifier alone is not a shortcut (AC-03.e): say so now, but keep recording so the key that
      // completes the combination still lands.
      if (MODIFIERS.has(e.key)) {
        const problem = validateBinding(id, bindingFromEvent(e), overrides);
        if (problem) error = tCode(problem.code, problem.args);
        return;
      }
      commit(id, bindingFromEvent(e));
    };
    // Released a modifier without any other key: a modifier-only shortcut.
    const onUp = (e: KeyboardEvent) => {
      if (MODIFIERS.has(e.key)) commit(id, bindingFromEvent(e));
    };
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('keyup', onUp, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('keyup', onUp, true);
    };
  });

  /** The modal's Escape/close while recording rejects Escape as a shortcut instead of closing. */
  function close() {
    if (recording) commit(recording, { key: 'Escape', code: 'Escape', mod_key: false, alt: false, shift: false });
    else onclose();
  }
</script>

<Modal title={t('shortcuts-editor-title')} testid="shortcut-editor" onclose={close}>
  <p class="hint">{t('shortcuts-editor-hint')}</p>
  <p class="error" role="alert" data-testid="shortcut-error">{error}</p>
  <ul>
    {#each ids as id (id)}
      {@const bindings = effective.get(id) ?? []}
      <li class="row" data-testid="shortcut-row" data-command={id}>
        <span class="name">{t(`palette-cmd-${id}`)}</span>
        <span class="keys">
          {#if recording === id}
            <span class="recording">{t('shortcuts-recording')}</span>
          {:else if bindings.length === 0}
            <span class="none">{t('shortcuts-none')}</span>
          {:else}
            {#each bindings as b, i (i)}<kbd aria-keyshortcuts={ariaKeyshortcuts(b)}>{bindingLabel(b)}</kbd>{/each}
          {/if}
        </span>
        <span class="actions">
          <button
            type="button"
            class="link"
            aria-pressed={recording === id}
            data-testid="shortcut-record"
            onclick={() => {
              error = '';
              recording = recording === id ? null : id;
            }}>{t('shortcuts-record')}</button
          >
          <button
            type="button"
            class="link"
            disabled={bindings.length === 0}
            data-testid="shortcut-disable"
            onclick={() => disable(id)}>{t('shortcuts-disable')}</button
          >
          <button
            type="button"
            class="link"
            disabled={!Object.hasOwn(overrides, id)}
            data-testid="shortcut-reset"
            onclick={() => reset(id)}>{t('shortcuts-reset')}</button
          >
        </span>
      </li>
    {/each}
  </ul>
</Modal>

<style>
  .hint {
    margin: 0 0 var(--space-3);
    color: var(--color-text-muted);
  }
  .error {
    margin: 0;
    color: var(--color-danger);
  }
  .error:empty {
    display: none;
  }
  ul {
    margin: var(--space-3) 0 0;
    padding: 0;
    list-style: none;
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-5);
    padding-block: var(--space-3);
    border-block-end: 1px solid var(--color-border);
  }
  .row:last-child {
    border-block-end: 0;
  }
  .name {
    flex: 1;
    min-inline-size: 0;
  }
  .keys {
    display: flex;
    gap: var(--space-3);
  }
  .recording {
    color: var(--color-link);
  }
  .none {
    color: var(--color-text-muted);
  }
  .actions {
    display: flex;
    gap: var(--space-2);
  }
  kbd {
    padding: var(--space-1) var(--space-3);
    border: 1px solid var(--color-border);
    border-block-end-width: calc(var(--border-width) * 2);
    border-radius: var(--radius-sm);
    background: var(--color-surface);
    font-family: inherit;
    font-size: var(--font-size-chrome);
  }
</style>
