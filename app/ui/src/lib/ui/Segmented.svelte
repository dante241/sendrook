<script lang="ts" generics="T extends string">
  // The one mode switch of the app (Pretty/Raw/Hex, Edit/Preview, sidebar sections): a group of toggle
  // buttons, exactly one pressed. Each option may carry its own test id and a count. One Tab stop (the
  // pressed option); arrows pick the previous / next option with wrap, Home / End the first / last, and
  // focus follows. A `readonly` one only shows where a flow is (import steps): no Tab stop, clicks and
  // keys change nothing.
  import { tick } from 'svelte';
  import { t } from '../i18n';

  interface Props {
    /** `countTestid` is the test id of the option's count. */
    options: readonly { value: T; labelKey: string; count?: number; testid?: string; countTestid?: string }[];
    value: T;
    /** `nav` stretches the control across its container (sidebar switcher). */
    variant?: 'default' | 'nav';
    /** `sm` fits a compact bar (console). */
    size?: 'sm' | 'md';
    /** Accessible name of the group, already translated. */
    label?: string;
    testid?: string;
    /** Shows the current option without letting the user change it. */
    readonly?: boolean;
    onchange?: (value: T) => void;
  }

  let { options, value = $bindable(), variant = 'default', size = 'md', label, testid, readonly = false, onchange }: Props = $props();

  let group: HTMLDivElement;

  const STEP: Record<string, number> = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 };

  function pick(next: T) {
    if (readonly || next === value) return;
    value = next;
    onchange?.(next);
  }

  async function onkeydown(e: KeyboardEvent, at: number) {
    if (readonly || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const n = options.length;
    const to = e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : e.key in STEP ? (at + STEP[e.key] + n) % n : null;
    if (to === null) return;
    e.preventDefault();
    pick(options[to].value);
    await tick();
    group.querySelectorAll('button')[to]?.focus();
  }

  const stop = $derived(Math.max(0, options.findIndex((o) => o.value === value)));
</script>

<div class={['seg', variant === 'nav' && 'nav', size === 'sm' && 'sm']} role="group" aria-label={label} data-testid={testid} bind:this={group}>
  {#each options as o, i (o.value)}
    <button
      type="button"
      class:on={o.value === value}
      data-testid={o.testid}
      aria-pressed={o.value === value}
      tabindex={!readonly && i === stop ? 0 : -1}
      onclick={() => pick(o.value)}
      onkeydown={(e) => onkeydown(e, i)}
    >
      {t(o.labelKey)}
      {#if o.count !== undefined}<span class="n" data-testid={o.countTestid}>{o.count}</span>{/if}
    </button>
  {/each}
</div>
