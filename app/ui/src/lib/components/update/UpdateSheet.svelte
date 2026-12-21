<script lang="ts">
  // The Update sheet (artboard UpdateAbout): app icon, title, version line, release notes as safe text,
  // the automatic-check box and Skip / Later / Install and Relaunch, with the download progress. Check for
  // Updates… states (checking, up to date, failed) show as Alerts. Mounted in the main window only.
  import { t, tCode } from '../../i18n';
  import Alert from '../../ui/Alert.svelte';
  import AppIcon from '../../ui/AppIcon.svelte';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import Check from '../../ui/Check.svelte';
  import Sheet from '../../ui/Sheet.svelte';
  import { settings } from '../../stores/settings';
  import { currentVersion, dismissError, installUpdate, phase, progress, remindLater, skipVersion, update, updateError } from '../../stores/update';

  type Block = { kind: 'heading' | 'text'; text: string } | { kind: 'list'; items: string[] };

  /**
   * Release notes as safe text (W6): `- ` / `* ` lines become bullets, `# ` lines and whole-line `**bold**`
   * become bold lines, anything else stays text; markup is never rendered.
   */
  function noteBlocks(notes: string): Block[] {
    const blocks: Block[] = [];
    for (const raw of notes.split(/\r?\n/)) {
      const line = raw.trim();
      if (!line) continue;
      const item = /^[-*•]\s+(.+)$/.exec(line)?.[1];
      const heading = /^#{1,6}\s+(.+)$/.exec(line)?.[1] ?? /^\*\*(.+)\*\*$/.exec(line)?.[1];
      const last = blocks.at(-1);
      if (item !== undefined) {
        if (last?.kind === 'list') last.items.push(item);
        else blocks.push({ kind: 'list', items: [item] });
      } else {
        blocks.push({ kind: heading === undefined ? 'text' : 'heading', text: heading ?? line });
      }
    }
    return blocks;
  }

  const downloading = $derived($phase === 'downloading');
  const blocks = $derived(noteBlocks($update?.notes ?? ''));
  const percent = $derived(
    $progress && $progress.total ? Math.min(100, Math.floor(($progress.downloaded * 100) / $progress.total)) : undefined,
  );
  const autoCheck = $derived($settings?.updates?.check ?? true);

  function setAutoCheck(check: boolean) {
    void settings.update((s) => ({ ...s, updates: { skipped_version: null, ...s.updates, check } }));
  }
</script>

{#if $update}
  <Sheet testid="update-sheet" onclose={() => !downloading && remindLater()}>
    {#snippet head(titleId)}
      <header class="head">
        <span class="icon"><AppIcon /></span>
        <div class="intro">
          <h2 id={titleId} data-testid="update-title">{t('update-title')}</h2>
          <p data-testid="update-body">{t('update-body', { version: $update.version, current: $update.current_version })}</p>
        </div>
      </header>
    {/snippet}
    <div class="content">
      {#if blocks.length > 0}
        <h3>{t('update-notes')}</h3>
        <Card surface="window" testid="update-notes">
          <div class="notes">
            {#each blocks as block, i (i)}
              {#if block.kind === 'list'}
                <ul>
                  {#each block.items as item, j (j)}<li>{item}</li>{/each}
                </ul>
              {:else if block.kind === 'heading'}
                <p class="strong">{block.text}</p>
              {:else}
                <p>{block.text}</p>
              {/if}
            {/each}
          </div>
        </Card>
      {/if}
      {#if downloading}
        <div class="download">
          <span class="caption">{t('update-downloading')}</span>
          <div
            class="track"
            role="progressbar"
            data-testid="update-progress"
            aria-label={t('update-downloading')}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={percent}
          >
            <div class={['fill', percent === undefined && 'unknown']} style:inline-size={percent === undefined ? undefined : `${percent}%`}></div>
          </div>
        </div>
      {/if}
    </div>
    {#snippet footer()}
      <div class="auto">
        <Check testid="update-auto-check" checked={autoCheck} onchange={(e) => setAutoCheck(e.currentTarget.checked)}>
          {t('update-auto-check')}
        </Check>
      </div>
      <div class="actions">
        <Button testid="update-skip" disabled={downloading} onclick={() => void skipVersion()}>{t('update-skip')}</Button>
        <Button testid="update-later" disabled={downloading} onclick={remindLater}>{t('update-later')}</Button>
        <Button testid="update-install" variant="default" disabled={downloading} onclick={() => void installUpdate()}>
          {t('update-install')}
        </Button>
      </div>
    {/snippet}
  </Sheet>
{/if}

{#if $phase === 'checking' && !$update}
  <Alert titleKey="update-checking" testid="update-checking" onclose={remindLater}>
    {#snippet icon()}<AppIcon small />{/snippet}
  </Alert>
{:else if $phase === 'up-to-date'}
  <Alert
    titleKey="update-up-to-date"
    title={t('update-up-to-date', { version: $currentVersion ?? '' })}
    testid="update-up-to-date"
    onclose={remindLater}
    actions={[{ labelKey: 'update-ok', variant: 'default', cancel: true, run: remindLater }]}
  >
    {#snippet icon()}<AppIcon small />{/snippet}
  </Alert>
{:else if $phase === 'error' && $updateError}
  <Alert
    titleKey={$updateError.code.replaceAll('.', '-')}
    title={tCode($updateError.code, $updateError.detail)}
    testid="update-error"
    onclose={dismissError}
    actions={[{ labelKey: 'update-ok', variant: 'default', cancel: true, run: dismissError }]}
  >
    {#snippet icon()}<AppIcon small />{/snippet}
  </Alert>
{/if}

<style>
  /* As the artboard: a 64 px icon beside the title column, 18 px apart; the notes start just under the icon. */
  .head {
    display: flex;
    gap: calc(var(--s1) * 4.5);
    padding: calc(var(--s1) * 5.5) var(--s6) 0;
  }
  .icon :global(.app-icon) {
    inline-size: calc(var(--s1) * 16);
    block-size: calc(var(--s1) * 16);
    border-radius: var(--r-app-icon-sm);
  }
  .intro {
    display: flex;
    flex-direction: column;
    gap: var(--s15);
    flex: 1;
    min-width: 0;
  }
  h2 {
    margin: 0;
    font-size: var(--fs-toolbar-title);
    font-weight: var(--fw-bold);
    line-height: var(--lh-normal);
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  .intro p {
    margin: 0;
    font-size: var(--fs-note);
    line-height: var(--lh-chat);
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  /* The notes and progress line up under the title column (24 px edge + 64 px icon + 18 px gap). */
  .content {
    display: flex;
    flex-direction: column;
    gap: var(--s15);
    padding-inline-start: calc(var(--s1) * 26.5 - var(--s5));
    padding-inline-end: calc(var(--s6) - var(--s5));
  }
  /* As the artboard: 7 px under the icon, the notes 6 px under it. */
  h3 {
    margin: calc(var(--s05) / -2) 0 calc(var(--s05) / -4);
    font-size: var(--fs-note);
    font-weight: var(--fw-bold);
    line-height: var(--lh-normal);
    color: var(--fg);
  }
  .notes {
    padding: calc(var(--s1) * 2.5) var(--s3);
    font-size: var(--fs-note);
    line-height: var(--lh-code);
    color: var(--fg);
    overflow-wrap: anywhere;
    user-select: text;
  }
  .notes p,
  .notes ul {
    margin: 0;
  }
  /* Bullets drawn as the artboard's inline "• ". */
  .notes ul {
    padding: 0;
    list-style: none;
  }
  .notes li::before {
    content: '• ';
  }
  .notes .strong {
    font-weight: var(--fw-bold);
  }
  .notes .strong:not(:first-child) {
    margin-block-start: var(--s15);
  }
  .download {
    display: flex;
    flex-direction: column;
    gap: var(--s1);
    margin-block-start: var(--s2);
  }
  .caption {
    font-size: var(--fs-small);
    color: var(--fg-2);
  }
  .track {
    block-size: var(--s15);
    border-radius: var(--r-pill);
    background: var(--fill-3);
    overflow: hidden;
  }
  .fill {
    block-size: 100%;
    border-radius: inherit;
    background: var(--accent);
  }
  /* Size unknown: a third of the track moves across. */
  .fill.unknown {
    inline-size: 33%;
    animation: indeterminate calc(var(--normal) * 6) var(--ease) infinite alternate;
  }
  @keyframes indeterminate {
    from {
      transform: translateX(0);
    }
    to {
      transform: translateX(200%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .fill.unknown {
      animation: none;
    }
  }
  /* The box sits on its own line, aligned with the title column, 12 px under the notes; the buttons go right
     under it, 24 px from the edge as the artboard. */
  .auto {
    display: flex;
    flex-basis: 100%;
    padding-inline-start: calc(var(--s1) * 26.5 - var(--s5));
    margin-block: calc(var(--s3) - var(--s4)) var(--s15);
    font-size: var(--fs-chrome);
    line-height: var(--lh-normal);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--s2);
    margin-inline: auto calc(var(--s6) - var(--s5));
  }
</style>
