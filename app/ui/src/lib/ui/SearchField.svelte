<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';
  import { t } from '../i18n';
  import Icon from './Icon.svelte';

  interface Props extends Omit<HTMLInputAttributes, 'class' | 'value' | 'placeholder' | 'size'> {
    value: string;
    /** Number of matches, shown after the text. */
    count?: number;
    /** Fluent key of the placeholder, which is also the field's accessible name. */
    placeholderKey: string;
    mono?: boolean;
    /** `sm` fits a compact bar (console). */
    size?: 'sm' | 'md';
    /** Leading magnifier; off where the bar already says what the field searches. */
    icon?: boolean;
    /** Test id of the input; the count and the clear button get `-count` / `-clear` after it. */
    testid?: string;
    onclear?: () => void;
  }

  let { value = $bindable(), count, placeholderKey, mono = false, size = 'md', icon = true, testid, onclear, onkeydown, ...rest }: Props = $props();

  let input: HTMLInputElement;

  function clear() {
    value = '';
    onclear?.();
  }

  // Escape empties a non-empty field and stops there; on an empty field it is left to the owner (closing a panel).
  function keydown(e: KeyboardEvent & { currentTarget: EventTarget & HTMLInputElement }) {
    onkeydown?.(e);
    if (e.defaultPrevented || e.key !== 'Escape' || !value) return;
    e.preventDefault();
    e.stopPropagation();
    clear();
  }
</script>

<label class={['search', mono && 'mono', size === 'sm' && 'sm']}>
  {#if icon}<Icon name="search" size={12} />{/if}
  <input
    {...rest}
    bind:this={input}
    bind:value
    type="text"
    data-testid={testid}
    placeholder={t(placeholderKey)}
    aria-label={rest['aria-label'] ?? t(placeholderKey)}
    onkeydown={keydown}
  />
  {#if count !== undefined}
    <span class="cnt" data-testid={testid && `${testid}-count`}>{count}</span>
  {/if}
  {#if value}
    <button
      type="button"
      class="clear"
      data-testid={testid && `${testid}-clear`}
      aria-label={t('ui-search-clear')}
      onclick={() => {
        clear();
        input.focus();
      }}
    >
      <Icon name="x" size={9} />
    </button>
  {/if}
</label>
