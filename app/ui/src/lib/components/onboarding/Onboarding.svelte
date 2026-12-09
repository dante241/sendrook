<script lang="ts">
  import type { ShortcutBinding } from '../../bindings';
  import { executeCommand, type CommandId } from '../../commands';
  import { t } from '../../i18n';
  import { bindingLabel, commandFor, effectiveBindings, type Overrides } from '../../shortcuts';
  import { settings } from '../../stores/settings';
  import Alert from '../../ui/Alert.svelte';
  import Button from '../../ui/Button.svelte';
  import IconTile from '../../ui/IconTile.svelte';
  import Kbd from '../../ui/Kbd.svelte';

  // First-run panel over the main window: teaches the send shortcut by sending the open request.
  // Pressing the send shortcut closes it and sends once; Skip or Esc closes it without sending.
  // Either way the panel is marked seen in the user settings, so it never comes back.
  let { overrides = {}, onclose }: { overrides?: Overrides; onclose: () => void } = $props();

  const bindings = $derived(effectiveBindings(overrides));
  const sendKeys = $derived(bindings.get('send')?.[0]);
  /** The hint for `id`: a binding with Cmd/Ctrl when it has one, since it also works from a text field. */
  const hint = (id: CommandId): ShortcutBinding | undefined => {
    const all = bindings.get(id) ?? [];
    return all.find((b) => b.mod_key || b.ctrl) ?? all[0];
  };
  const paletteKeys = $derived(hint('palette'));
  const cheatsheetKeys = $derived(hint('cheatsheet'));

  let done = false;

  function finish(send: boolean) {
    if (done) return;
    done = true;
    onclose();
    void settings.update((s) => ({ ...s, onboarding_seen: true }));
    if (send) void executeCommand('send');
  }

  // The app's shortcuts stand aside while a modal is open, so the panel answers the send keys itself.
  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || commandFor(e, overrides) !== 'send') return;
    e.preventDefault();
    e.stopPropagation();
    finish(true);
  }
</script>

<Alert titleKey="onboarding-title" role="dialog" testid="onboarding" {onkeydown} onclose={() => finish(false)}>
  <div class="ob">
    <IconTile name="send" />
    <p class="body">{t('onboarding-body')}</p>
    {#if sendKeys}
      <p class="press">
        <span>{t('onboarding-press')}</span>
        <span data-testid="onboarding-send-keys"><Kbd>{bindingLabel(sendKeys)}</Kbd></span>
        <span>{t('onboarding-to-send')}</span>
      </p>
    {/if}
    {#if paletteKeys || cheatsheetKeys}
      <p class="hints">
        {#if paletteKeys}<span><Kbd>{bindingLabel(paletteKeys)}</Kbd> {t('onboarding-hint-palette')}</span>{/if}
        {#if cheatsheetKeys}<span><Kbd>{bindingLabel(cheatsheetKeys)}</Kbd> {t('onboarding-hint-cheatsheet')}</span>{/if}
      </p>
    {/if}
    <Button variant="link" testid="onboarding-skip" onclick={() => finish(false)}>{t('onboarding-skip')}</Button>
  </div>
</Alert>

<style>
  .ob {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--s3);
    font-size: var(--fs-chrome);
  }
  p {
    margin: 0;
  }
  .body {
    color: var(--fg-2);
    line-height: var(--lh-tight);
  }
  .press {
    display: flex;
    align-items: center;
    gap: var(--s2);
    padding: var(--s2) var(--s4);
    border-radius: var(--r-lg);
    background: var(--bg);
  }
  .hints {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--s4);
    font-size: var(--fs-small);
    color: var(--fg-2);
  }
</style>
