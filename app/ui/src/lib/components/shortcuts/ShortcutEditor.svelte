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
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';

  // Shortcut editor (Settings › Shortcuts): one row per command that has or had a shortcut. Record
  // captures the next combination, Disable saves `[]`, Reset removes the override. Every change goes
  // out as a whole new override map through `onchange`; nothing invalid or conflicting is ever sent.
  let { overrides, onchange }: { overrides: Overrides; onchange: (next: Overrides) => void } = $props();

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

  // Recording owns the keyboard, Escape included: it is refused as a shortcut like any invalid combo.
  $effect(() => {
    const id = recording;
    if (!id) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.isComposing) return;
      e.preventDefault();
      e.stopPropagation();
      // A modifier alone is only the start of a combination: wait for the key that completes it.
      if (MODIFIERS.has(e.key)) {
        error = '';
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
</script>

<div class="editor" data-testid="shortcut-editor">
  <p class="cap">{t('shortcuts-editor-hint')}</p>
  <p class="error" role="alert" data-testid="shortcut-error">{error}</p>
  <Card>
    <ul>
      {#each ids as id (id)}
        {@const bindings = effective.get(id) ?? []}
        <li class="shortcut" data-testid="shortcut-row" data-command={id}>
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
            <Button
              size="sm"
              aria-pressed={recording === id}
              testid="shortcut-record"
              onclick={() => {
                error = '';
                recording = recording === id ? null : id;
              }}>{t('shortcuts-record')}</Button
            >
            <Button size="sm" disabled={bindings.length === 0} testid="shortcut-disable" onclick={() => disable(id)}
              >{t('shortcuts-disable')}</Button
            >
            <Button size="sm" disabled={!Object.hasOwn(overrides, id)} testid="shortcut-reset" onclick={() => reset(id)}
              >{t('shortcuts-reset')}</Button
            >
          </span>
        </li>
      {/each}
    </ul>
  </Card>
</div>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--s3);
  }
  .cap {
    margin: 0 var(--s1);
  }
  .error {
    margin: 0;
    color: var(--err);
  }
  .error:empty {
    display: none;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .shortcut {
    display: flex;
    align-items: center;
    gap: var(--s3);
    padding: var(--s15) var(--s3);
    border-block-start: var(--hairline) solid var(--sep-soft);
  }
  .shortcut:first-child {
    border-block-start: 0;
  }
  .name {
    flex: 1;
    min-inline-size: 0;
  }
  .keys {
    display: flex;
    gap: var(--s15);
  }
  .recording {
    color: var(--link);
  }
  .none {
    color: var(--fg-2);
  }
  .actions {
    display: flex;
    gap: var(--s1);
  }
  .actions :global(button[aria-pressed='true']) {
    background: var(--bg-3);
    color: var(--fg);
  }
  kbd {
    padding: var(--s05) var(--s15);
    border: 1px solid var(--sep);
    border-block-end-width: calc(var(--hairline) * 2);
    border-radius: var(--r-xs);
    background: var(--bg-2);
    font-family: inherit;
    font-size: var(--fs-chrome);
  }
</style>
