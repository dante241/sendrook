<script lang="ts">
  import type { ShortcutBinding } from '../../bindings';
  import { executeCommand, type CommandId } from '../../commands';
  import { t } from '../../i18n';
  import { bindingJoiner, bindingParts, commandFor, effectiveBindings, type Overrides } from '../../shortcuts';
  import { settings } from '../../stores/settings';
  import Alert from '../../ui/Alert.svelte';
  import AppIcon from '../../ui/AppIcon.svelte';
  import Button from '../../ui/Button.svelte';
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
  /** Between the keys of a shortcut off macOS (`Ctrl+K`); macOS shows the symbols side by side. */
  const joiner = bindingJoiner();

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

{#snippet keys(binding: ShortcutBinding, large = false)}
  {#each bindingParts(binding) as part, i (i)}{#if i > 0 && joiner}{joiner}{/if}<Kbd {large}>{part}</Kbd>{/each}
{/snippet}

{#snippet icon()}<AppIcon small />{/snippet}

<Alert titleKey="onboarding-title" role="dialog" testid="onboarding" {icon} {onkeydown} onclose={() => finish(false)}>
  <p class="body">{t('onboarding-body')}</p>
  {#if sendKeys}
    <p class="press">
      <span>{t('onboarding-press')}</span>
      <span class="keys" data-testid="onboarding-send-keys">{@render keys(sendKeys, true)}</span>
      <span>{t('onboarding-to-send')}</span>
    </p>
  {/if}
  {#if paletteKeys || cheatsheetKeys}
    <p class="hints">
      {#if paletteKeys}<span class="keys">{@render keys(paletteKeys)} {t('onboarding-hint-palette')}</span>{/if}
      {#if cheatsheetKeys}<span class="keys">{@render keys(cheatsheetKeys)} {t('onboarding-hint-cheatsheet')}</span>{/if}
    </p>
  {/if}
  <span class="skip"><Button variant="link" testid="onboarding-skip" onclick={() => finish(false)}>{t('onboarding-skip')}</Button></span>
</Alert>

<style>
  p {
    margin: 0;
  }
  .body {
    color: var(--fg-2);
    font-size: var(--fs-chrome);
    line-height: var(--lh-relaxed);
  }
  .press {
    display: flex;
    align-items: center;
    gap: var(--s15);
    margin-block-start: var(--s2);
    padding: calc(var(--s1) * 2.5) var(--s4);
    border-radius: var(--r-lg);
    background: var(--bg);
    font-size: var(--fs-chrome);
  }
  .keys {
    display: inline-flex;
    align-items: center;
    gap: var(--s1);
  }
  .press .keys {
    gap: var(--s15);
  }
  .hints {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: calc(var(--s1) * 4.5);
    margin-block-start: var(--s15);
    font-size: var(--fs-mono);
    color: var(--fg-2);
  }
  .skip {
    margin-block-start: var(--s15);
    font-size: var(--fs-mono);
  }
</style>
