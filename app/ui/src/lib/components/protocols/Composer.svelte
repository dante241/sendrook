<script lang="ts">
  // The composer of an open WebSocket: the format (Text / JSON / Binary as base64), the saved messages
  // of the request (pick one to fill the composer; Save current… names the text and adds it), the text
  // and Send (also Mod+Enter, through the window's Send). A refused message (`ws.json_invalid`…) shows
  // its translated error under the text and adds no row. On a Socket.IO session the composer is the
  // event name, its arguments (a JSON array in a code editor) and Ack instead of the format and text;
  // the engine judges the arguments (`sio.emit_invalid`), the composer does not.
  import { EditorView } from '@codemirror/view';
  import { untrack } from 'svelte';
  import type { MessageFormat, SavedEmit, SavedMessage } from '../../bindings';
  import { createEditor } from '../../cm';
  import { t, tCode } from '../../i18n';
  import { errorInfo } from '../../ipc';
  import { bindingLabel, effectiveBindings } from '../../shortcuts';
  import { emit, send } from '../../stores/session';
  import { settings } from '../../stores/settings';
  import Button from '../../ui/Button.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import Switch from '../../ui/Switch.svelte';
  import TextField from '../../ui/TextField.svelte';
  import { setComposer } from './index';

  type Props = {
    tabId: string;
    /** Whether the session is open, so Send can go. */
    live: boolean;
  } & (
    | {
        kind: 'websocket';
        /** The request's saved messages. */
        saved: readonly SavedMessage[];
        /** Saves the saved messages with one more. */
        onsave: (messages: SavedMessage[]) => void;
      }
    | {
        kind: 'socketio';
        /** The request's saved emits. */
        saved: readonly SavedEmit[];
        /** Saves the saved emits with one more. */
        onsave: (messages: SavedEmit[]) => void;
      }
  );

  let props: Props = $props();
  const tabId = $derived(props.tabId);
  const live = $derived(props.live);
  const sio = $derived(props.kind === 'socketio');

  const uid = $props.id();
  const FORMATS = [
    { value: 'text', labelKey: 'realtime-composer-text' },
    { value: 'json', labelKey: 'realtime-composer-json' },
    { value: 'binary', labelKey: 'realtime-composer-binary' },
  ] as const;
  const SAVE = 'save';

  let format = $state<MessageFormat>('text');
  let text = $state('');
  let event = $state('');
  let args = $state('');
  let ack = $state(false);
  let argsHost = $state<HTMLDivElement>();
  let argsView: EditorView | null = null;
  let error = $state('');
  let naming = $state(false);
  let name = $state('');
  /** Bumped to put the Saved messages pop-up back on its title after a pick. */
  let picks = $state(0);
  /** The window's Send shortcut, which sends from the composer too. */
  const sendKeys = $derived.by(() => {
    const b = effectiveBindings($settings?.shortcuts ?? {}).get('send')?.[0];
    return b ? bindingLabel(b) : null;
  });

  const savedOptions = $derived([
    { value: '', label: t('realtime-composer-saved'), disabled: true },
    ...props.saved.map((m, i) => ({ value: String(i), label: m.name })),
    { value: SAVE, label: t('realtime-composer-save') },
  ]);

  // The arguments' code editor, while the composer is the Socket.IO one.
  $effect(() => {
    if (!argsHost) return;
    argsView = createEditor({
      parent: argsHost,
      doc: untrack(() => args),
      lang: 'json',
      onChange: (doc) => {
        args = doc;
        error = '';
      },
      extensions: [EditorView.contentAttributes.of({ 'aria-label': t('sio-args') })],
    });
    return () => {
      argsView?.destroy();
      argsView = null;
    };
  });

  function showArgs(next: string) {
    args = next;
    if (argsView && argsView.state.doc.toString() !== next) {
      argsView.dispatch({ changes: { from: 0, to: argsView.state.doc.length, insert: next } });
    }
  }

  async function sendIt() {
    if (!live || (!sio && text === '')) return;
    error = '';
    try {
      if (sio) await emit(tabId, { event, args, ack });
      else await send(tabId, { format, text });
    } catch (e) {
      const info = errorInfo(e);
      error = tCode(info.code, { message: info.message, ...info.detail });
    }
  }

  $effect(() => setComposer(tabId, sendIt));

  function pickSaved(value: string) {
    picks++;
    if (value === SAVE) {
      name = '';
      naming = true;
      return;
    }
    error = '';
    if (props.kind === 'socketio') {
      const m = props.saved[Number(value)];
      if (!m) return;
      event = m.event;
      showArgs(m.args ?? '');
      ack = m.ack ?? false;
      return;
    }
    const m = props.saved[Number(value)];
    if (!m) return;
    format = m.format;
    text = m.text;
  }

  function save() {
    const trimmed = name.trim();
    if (!trimmed) return;
    if (props.kind === 'socketio') props.onsave([...props.saved, { name: trimmed, event, args, ack }]);
    else props.onsave([...props.saved, { name: trimmed, format, text }]);
    naming = false;
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    save();
  }

  function onNameKey(e: KeyboardEvent) {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    save();
  }
</script>

<div class="composer" data-testid="composer">
  <div class="controls">
    {#if sio}
      <label class="cap" for="{uid}-event">{t('sio-event')}</label>
      <span class="event">
        <TextField
          id="{uid}-event"
          testid="sio-event"
          mono
          spellcheck="false"
          autocomplete="off"
          placeholder={t('sio-event-placeholder')}
          bind:value={event}
          oninput={() => (error = '')}
        />
      </span>
      <label class="ack">
        <Switch bind:checked={ack} label={t('sio-ack')} testid="sio-ack" />
        <span class="cap" aria-hidden="true">{t('sio-ack')}</span>
      </label>
    {:else}
      <Segmented options={FORMATS} bind:value={format} testid="composer-format" />
    {/if}
    <span class="grow"></span>
    {#key picks}
      <PopUp testid="composer-saved" value="" options={savedOptions} plain aria-label={t('realtime-composer-saved')} onchange={pickSaved} />
    {/key}
  </div>
  {#if sio}
    <span class="cap" aria-hidden="true">{t('sio-args')}</span>
    <div class="input text args" data-testid="sio-args" bind:this={argsHost}></div>
  {:else}
    <textarea
      class="input text"
      data-testid="composer-text"
      aria-label={t('realtime-detail-title')}
      spellcheck="false"
      bind:value={text}
      oninput={() => (error = '')}
    ></textarea>
  {/if}
  <div class="send">
    {#if error}<p class="err" role="alert" data-testid={sio ? 'sio-error' : undefined}>{error}</p>{/if}
    <!-- The shortcut as plain text after the label, as the artboard's `Send ⌘↵`. -->
    <Button variant="default" testid="composer-send" disabled={!live} onclick={sendIt}>
      {sendKeys ? `${t('realtime-composer-send')} ${sendKeys}` : t('realtime-composer-send')}
    </Button>
  </div>
</div>

{#if naming}
  <Sheet title={t('realtime-composer-save')} width="sm" onclose={() => (naming = false)}>
    <form id="{uid}-form" onsubmit={submit}>
      <FormRow label={t('body-field-name')} id="{uid}-name">
        <TextField bind:value={name} aria-labelledby="{uid}-name" onkeydown={onNameKey} />
      </FormRow>
    </form>
    {#snippet footer()}
      <Button onclick={() => (naming = false)}>{t('editor-cancel')}</Button>
      <Button variant="default" type="submit" form="{uid}-form" disabled={name.trim() === ''}>{t('editor-save')}</Button>
    {/snippet}
  </Sheet>
{/if}

<style>
  .composer {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    min-inline-size: 0;
  }
  /* Not the kit's fixed-height `.bar`: the controls wrap on a narrow pane and keep every line's height. */
  .controls {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s2);
    align-items: center;
  }
  .grow {
    flex: 1;
  }
  .cap {
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  /* The event name takes what the line has left, down to a short field before it wraps. */
  .event {
    display: flex;
    flex: 1 1 calc(var(--s5) * 6);
    min-inline-size: 0;
  }
  .event > :global(input) {
    flex: 1;
    min-inline-size: 0;
  }
  .ack {
    display: inline-flex;
    gap: var(--s2);
    align-items: center;
  }
  /* The code editor fills the field and scrolls inside it. */
  .args {
    display: flex;
    padding: 0;
    overflow: hidden;
  }
  .args > :global(.cm-editor) {
    flex: 1;
    min-inline-size: 0;
  }
  .text {
    block-size: calc(var(--s1) * 16);
    min-block-size: calc(var(--s1) * 16);
    font-family: var(--mono);
    font-size: var(--fs-mono);
  }
  /* The refusal left, Send at the right under the text. */
  .send {
    display: flex;
    gap: var(--s2);
    align-items: center;
    justify-content: flex-end;
  }
  .err {
    flex: 1;
    min-inline-size: 0;
    margin: 0;
    color: var(--err);
  }
</style>
