<script lang="ts">
  // The composer of an open WebSocket: the format (Text / JSON / Binary as base64), the saved messages
  // of the request (pick one to fill the composer; Save current… names the text and adds it), the text
  // and Send (also Mod+Enter, through the window's Send). A refused message (`ws.json_invalid`…) shows
  // its translated error under the text and adds no row.
  import type { MessageFormat, SavedMessage } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo } from '../../ipc';
  import { send } from '../../stores/session';
  import Button from '../../ui/Button.svelte';
  import FormRow from '../../ui/FormRow.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import Segmented from '../../ui/Segmented.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import TextField from '../../ui/TextField.svelte';
  import { setComposer } from './index';

  interface Props {
    tabId: string;
    /** The request's saved messages. */
    saved: readonly SavedMessage[];
    /** Whether the session is open, so Send can go. */
    live: boolean;
    /** Saves the saved messages with one more. */
    onsave: (messages: SavedMessage[]) => void;
  }

  let { tabId, saved, live, onsave }: Props = $props();

  const uid = $props.id();
  const FORMATS = [
    { value: 'text', labelKey: 'realtime-composer-text' },
    { value: 'json', labelKey: 'realtime-composer-json' },
    { value: 'binary', labelKey: 'realtime-composer-binary' },
  ] as const;
  const SAVE = 'save';

  let format = $state<MessageFormat>('text');
  let text = $state('');
  let error = $state('');
  let naming = $state(false);
  let name = $state('');
  /** Bumped to put the Saved messages pop-up back on its title after a pick. */
  let picks = $state(0);

  const savedOptions = $derived([
    { value: '', label: t('realtime-composer-saved'), disabled: true },
    ...saved.map((m, i) => ({ value: String(i), label: m.name })),
    { value: SAVE, label: t('realtime-composer-save') },
  ]);

  async function sendIt() {
    if (!live || text === '') return;
    error = '';
    try {
      await send(tabId, { format, text });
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
    const m = saved[Number(value)];
    if (!m) return;
    format = m.format;
    text = m.text;
    error = '';
  }

  function save() {
    const trimmed = name.trim();
    if (!trimmed) return;
    onsave([...saved, { name: trimmed, format, text }]);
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
  <div class="bar">
    <Segmented options={FORMATS} bind:value={format} size="sm" testid="composer-format" />
    {#key picks}
      <PopUp testid="composer-saved" value="" options={savedOptions} size="sm" aria-label={t('realtime-composer-saved')} onchange={pickSaved} />
    {/key}
    <span class="grow"></span>
    <Button variant="default" size="sm" testid="composer-send" disabled={!live} onclick={sendIt}>{t('realtime-composer-send')}</Button>
  </div>
  <textarea
    class="input text"
    data-testid="composer-text"
    aria-label={t('realtime-detail-title')}
    spellcheck="false"
    bind:value={text}
    oninput={() => (error = '')}
  ></textarea>
  {#if error}<p class="err" role="alert">{error}</p>{/if}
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
    gap: var(--s1);
    min-inline-size: 0;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s2);
    align-items: center;
  }
  .grow {
    flex: 1;
  }
  .text {
    min-block-size: calc(var(--s5) * 3);
    font-family: var(--mono);
    font-size: var(--fs-mono);
  }
  .err {
    margin: 0;
    color: var(--err);
  }
</style>
