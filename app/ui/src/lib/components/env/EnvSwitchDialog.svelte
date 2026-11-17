<script lang="ts">
  import { onMount } from 'svelte';
  import { currentLang, t } from '../../i18n';
  import { env } from '../../stores/env';
  import Modal from '../common/Modal.svelte';
  import { sortedEnvironments } from './sorted';

  // Palette "Switch environment": a listbox of "No environment" and every environment; arrows move the
  // highlight, Enter or a click makes it active and closes.
  let { onclose }: { onclose: () => void } = $props();

  const uid = $props.id();
  const snapshot = env.snapshot;
  const choices = $derived([
    { id: null as string | null, name: t('env-none') },
    ...sortedEnvironments($snapshot?.environments ?? [], currentLang()).map((e) => ({ id: e.id as string | null, name: e.name })),
  ]);
  const current = $derived(Math.max(0, choices.findIndex((c) => c.id === ($snapshot?.active ?? null))));
  let moved = $state<number | null>(null);
  const highlighted = $derived(Math.min(moved ?? current, choices.length - 1));

  onMount(() => void env.load());

  async function pick(index: number) {
    const choice = choices[index];
    if (!choice) return;
    await env.select(choice.id);
    onclose();
  }

  function onkeydown(e: KeyboardEvent) {
    const last = choices.length - 1;
    const step: Record<string, number> = { ArrowDown: highlighted + 1, ArrowUp: highlighted - 1, Home: 0, End: last };
    if (e.key in step) {
      e.preventDefault();
      moved = Math.min(Math.max(step[e.key], 0), last);
      document.getElementById(`${uid}-${moved}`)?.scrollIntoView({ block: 'nearest' });
    } else if (e.key === 'Enter') {
      e.preventDefault();
      void pick(highlighted);
    }
  }
</script>

<Modal title={t('env-switch-title')} testid="env-switch-dialog" {onclose}>
  <ul
    role="listbox"
    tabindex="0"
    aria-label={t('env-switch-title')}
    aria-activedescendant="{uid}-{highlighted}"
    {onkeydown}
  >
    {#each choices as choice, i (choice.id ?? '')}
      <!-- svelte-ignore a11y_click_events_have_key_events (the listbox handles the keys) -->
      <li
        id="{uid}-{i}"
        role="option"
        data-testid="env-option"
        aria-selected={i === highlighted}
        class:current={i === current}
        title={choice.name}
        onclick={() => pick(i)}
      >
        {choice.name}
      </li>
    {/each}
  </ul>
</Modal>

<style>
  ul {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    padding: var(--space-2) var(--space-4);
    border-radius: var(--radius-sm);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  li[aria-selected='true'] {
    background: var(--color-palette-selected);
  }
  li.current {
    font-weight: var(--font-weight-semibold);
  }
</style>
