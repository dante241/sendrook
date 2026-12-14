<script lang="ts">
  // The trust question before the first send that would run a workspace's scripts: the app icon with a
  // warning badge, where the scripts came from and how many there are, and three answers. Trust is the
  // default (Return); Esc answers Don't Run Scripts.
  import type { WorkspaceTrust } from '../../bindings';
  import { t } from '../../i18n';
  import type { TrustAnswer } from '../../trust';
  import Alert from '../../ui/Alert.svelte';
  import AppIcon from '../../ui/AppIcon.svelte';
  import Icon from '../../ui/Icon.svelte';

  let { trust, name, onanswer }: { trust: WorkspaceTrust; name: string; onanswer: (answer: TrustAnswer) => void } =
    $props();

  /** The non-zero parts of the script count: collection, folders, requests. */
  const parts = $derived(
    [
      trust.census.collection && t('trust-part-collection'),
      trust.census.folders > 0 && t('trust-part-folders', { count: trust.census.folders }),
      trust.census.requests > 0 && t('trust-part-requests', { count: trust.census.requests }),
    ]
      .filter(Boolean)
      .join(', '),
  );

  const commands = $derived(trust.census.commands ?? 0);

  function onkeydown(e: KeyboardEvent) {
    // Return picks Trust unless the focus is on another answer, which Return presses itself.
    const on = (e.target as HTMLElement).closest('button');
    if (e.key !== 'Enter' || (on && on.dataset.testid !== 'trust-alert-trust')) return;
    e.preventDefault();
    onanswer('trust');
  }
</script>

<Alert
  titleKey="trust-title"
  title={t('trust-title', { name })}
  testid="trust-alert"
  titleTestid="trust-alert-title"
  {onkeydown}
  onclose={() => onanswer('deny')}
  actions={[
    { labelKey: 'trust-action-trust', variant: 'default', testid: 'trust-alert-trust', run: () => onanswer('trust') },
    { labelKey: 'trust-action-deny', variant: 'normal', testid: 'trust-alert-deny', run: () => onanswer('deny') },
    { labelKey: 'trust-action-review', variant: 'normal', testid: 'trust-alert-review', run: () => onanswer('review') },
  ]}
>
  {#snippet icon()}
    <span class="ico">
      <AppIcon small />
      <span class="badge"><Icon name="triangle-alert" size={16} label={t('trust-badge')} onTile /></span>
    </span>
  {/snippet}
  <!-- Scripts and local MCP commands are counted apart; a count of zero is not mentioned. -->
  <div class="body" data-testid="trust-alert-body">
    {#if trust.census.total > 0 || commands === 0}
      <p>{t('trust-body', { origin: trust.origin, total: trust.census.total, parts })}</p>
    {/if}
    {#if commands > 0}<p>{t('trust-part-commands', { count: commands })}</p>{/if}
  </div>
  {#if trust.census.total > 0 || commands === 0}<p class="hint">{t('trust-hint')}</p>{/if}
  {#if commands > 0}<p class="hint">{t('trust-hint-commands')}</p>{/if}
</Alert>

<style>
  .ico {
    position: relative;
    display: inline-flex;
  }
  /* The warning badge on the icon's lower right corner, ringed in the alert's colour. */
  .badge {
    position: absolute;
    inset-inline-end: calc(var(--s1) * -1.5);
    inset-block-end: calc(var(--s1) * -1.5);
    display: flex;
    align-items: center;
    justify-content: center;
    inline-size: calc(var(--s1) * 7);
    block-size: calc(var(--s1) * 7);
    border-radius: var(--r-pill);
    background: var(--warn);
    color: var(--bg-sheet);
    outline: calc(var(--hairline) * 2) solid var(--bg-sheet);
  }
  .body,
  .hint {
    margin: 0;
    font-size: var(--fs-small);
    line-height: var(--lh-relaxed);
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--s1);
  }
  .body p {
    margin: 0;
  }
  .hint {
    color: var(--fg-2);
  }
</style>
