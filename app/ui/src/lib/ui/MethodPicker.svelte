<script lang="ts">
  // The method pop-up of the URL bar: a select-only combobox whose list is drawn in the app (a native
  // menu cannot colour its items), each method in its colour with a check on the current one. The focus
  // stays on the button: Down / Up / Enter / Space open the list on the current method, the arrows and
  // Home / End move, Enter / Space pick, Escape and Tab close, and typing jumps to the method that starts
  // with the typed letters. A press outside closes it.
  import { tick } from 'svelte';
  import Icon from './Icon.svelte';
  import Menu from './Menu.svelte';
  import type { MenuItem } from './menu';
  import { methodLook } from './method';

  interface Option {
    value: string;
    label: string;
    /** Colour class of a method (`m-get`); none for an action such as Custom…. */
    class?: string;
  }

  interface Props {
    value: string;
    options: readonly Option[];
    disabled?: boolean;
    /** Accessible name, already translated. */
    label: string;
    testid: string;
    onpick: (value: string) => void;
  }

  let { value, options, disabled = false, label, testid, onpick }: Props = $props();

  const uid = $props.id();
  const listId = `${uid}-list`;
  let open = $state(false);
  let highlight = $state(-1);
  let root = $state<HTMLElement>();
  let button = $state<HTMLButtonElement>();

  type Item = MenuItem & { value: string };
  const items = $derived<Item[]>(
    options.map((o, i) => ({
      id: `${uid}-opt-${i}`,
      value: o.value,
      label: o.label,
      class: o.class,
      checked: o.value === value,
      testid: `${testid}-option-${o.value}`,
    })),
  );
  const current = $derived(options.find((o) => o.value === value));
  /** The face shows a method as its badge does (DEL, OPT); an action such as Custom… by its label. */
  const face = $derived(current?.class ? methodLook(value).short : (current?.label ?? value));

  function show(at = options.findIndex((o) => o.value === value)) {
    open = true;
    highlight = at;
  }

  function close() {
    open = false;
    highlight = -1;
    typed = '';
  }

  function pick(item: Item) {
    close();
    onpick(item.value);
  }

  async function move(to: number) {
    highlight = (to + items.length) % items.length;
    await tick();
    document.getElementById(items[highlight].id)?.scrollIntoView?.({ block: 'nearest' });
  }

  // Type-ahead: letters typed within a short pause form one prefix.
  let typed = '';
  let typedAt = 0;
  function typeAhead(key: string) {
    const now = Date.now();
    typed = now - typedAt > 700 ? key : typed + key;
    typedAt = now;
    const n = items.length;
    // A single letter moves on from the highlighted item, so repeating it cycles through its methods.
    const start = typed.length === 1 ? highlight + 1 : Math.max(highlight, 0);
    for (let step = 0; step < n; step++) {
      const i = (start + step) % n;
      if (items[i].label.toLowerCase().startsWith(typed.toLowerCase())) {
        if (!open) show(i);
        else void move(i);
        return;
      }
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const key = e.key;
    if (!open) {
      if (key === 'ArrowDown' || key === 'ArrowUp' || key === 'Enter' || key === ' ') {
        e.preventDefault();
        show();
      } else if (key.length === 1 && key !== ' ') typeAhead(key);
      return;
    }
    if (key === 'ArrowDown' || key === 'ArrowUp') {
      e.preventDefault();
      void move(highlight < 0 && key === 'ArrowUp' ? -1 : highlight + (key === 'ArrowDown' ? 1 : -1));
    } else if (key === 'Home' || key === 'End') {
      e.preventDefault();
      void move(key === 'Home' ? 0 : -1);
    } else if (key === 'Enter' || (key === ' ' && Date.now() - typedAt > 700)) {
      e.preventDefault();
      if (highlight >= 0) pick(items[highlight]);
      else close();
    } else if (key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (key === 'Tab') {
      close();
    } else if (key.length === 1) {
      e.preventDefault();
      typeAhead(key);
    }
  }

  $effect(() => {
    if (!open) return;
    const outside = (e: PointerEvent) => {
      if (!root?.contains(e.target as Node)) close();
    };
    window.addEventListener('pointerdown', outside, true);
    return () => window.removeEventListener('pointerdown', outside, true);
  });

  $effect(() => {
    if (disabled) close();
  });
</script>

<span class="mpick" bind:this={root}>
  <button
    type="button"
    class="pop lg"
    role="combobox"
    data-testid={testid}
    data-value={value}
    aria-label={label}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-controls={open ? listId : undefined}
    aria-activedescendant={open && highlight >= 0 ? items[highlight]?.id : undefined}
    title={current?.class ? value : undefined}
    {disabled}
    bind:this={button}
    onclick={() => {
      // WebKit leaves a clicked button unfocused; the keys of the open list go to it.
      button?.focus();
      if (open) close();
      else show();
    }}
    {onkeydown}
  >
    <span class="face">{face}</span>
    <span class="chev" aria-hidden="true"><Icon name="chevrons-up-down" size={10} /></span>
  </button>
  {#if open}
    <div class="list" id={listId}>
      <Menu {items} active={highlight} {label} testid="{testid}-menu" onpick={pick} />
    </div>
  {/if}
</span>

<style>
  .mpick {
    position: relative;
    display: flex;
    min-inline-size: 0;
  }
  .pop {
    flex: 1;
    min-inline-size: 0;
    color: inherit;
    font: inherit;
    /* A rounded rectangle like the URL field beside it. */
    border-radius: var(--r-inset);
  }
  .pop:disabled {
    color: var(--fg-3);
  }
  .face {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* The list drops below the button, aligned to its start; methods in mono so their names line up. */
  .list :global(.menu) {
    inset-block-start: calc(100% + var(--s1));
    inset-inline-start: 0;
    min-inline-size: calc(var(--s1) * 40);
    font-family: var(--mono);
    font-size: var(--fs-mono);
    font-weight: var(--fw-semibold);
  }
  /* Custom… reads as an action, in the interface font and the text colour (not the method's). */
  .list :global(.mi:not([class*='m-'])) {
    font-family: var(--font);
    font-weight: var(--fw-regular);
  }
  .list :global(.mi:not([class*='m-'], .on)) {
    color: var(--fg);
  }
</style>
