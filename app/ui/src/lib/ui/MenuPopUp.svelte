<script lang="ts" generics="T extends string">
  // A pop-up button whose list is the app's own menu, not the platform's: the same face as `PopUp`
  // (value, chevrons), a `Menu` under it with group headers and a check mark on the current option.
  // Focus stays on the face: Enter, Space and the arrows open the list on the current option, the arrows
  // move (Home / End, a letter jumps to the next option starting with it), Enter or Space picks, Escape
  // or Tab closes. A click outside closes it.
  import { tick } from 'svelte';
  import Icon from './Icon.svelte';
  import Menu from './Menu.svelte';
  import type { MenuItem } from './menu';

  type Option = {
    value: T;
    label: string;
    /** Text of the face when this option is the value (default `label`). */
    face?: string;
    /** Options sharing a group are listed under that header (consecutive ones). */
    group?: string;
    /** Marked as current besides the option of `value` (e.g. the request kind of a method list). */
    current?: boolean;
    disabled?: boolean;
    /** Class of its menu row, e.g. a method colour. */
    class?: string;
  };

  interface Props {
    value: T;
    options: readonly Option[];
    size?: 'md' | 'lg';
    disabled?: boolean;
    /** Accessible name, already translated. */
    label: string;
    testid?: string;
    onchange?: (value: T) => void;
    /** The list may open soon: the pointer or the focus reached the face, or it is opening. */
    onprepare?: () => void;
  }

  let { value, options, size = 'md', disabled = false, label, testid, onchange, onprepare }: Props = $props();

  const uid = $props.id();
  type Item = MenuItem & { option?: Option };
  const items = $derived.by(() => {
    const list: Item[] = [];
    let group: string | undefined;
    options.forEach((o, i) => {
      if (o.group !== undefined && o.group !== group) list.push({ id: `${uid}-g${i}`, label: o.group, heading: true });
      group = o.group;
      list.push({
        id: `${uid}-o${i}`,
        label: o.label,
        option: o,
        disabled: o.disabled,
        checked: o.value === value || Boolean(o.current),
        class: o.class,
        testid: testid ? `${testid}-option` : undefined,
      });
    });
    return list;
  });
  const face = $derived.by(() => {
    const o = options.find((o) => o.value === value);
    return o ? (o.face ?? o.label) : '';
  });

  let button = $state<HTMLButtonElement>();
  let open = $state<{ left: number; top: number; room: number } | null>(null);
  /** Room kept between the list and the window's bottom edge, px. */
  const GAP = 12;
  let active = $state(-1);

  const pickable = (i: number) => items[i] && !items[i].heading && !items[i].disabled;

  async function show() {
    if (!button || disabled) return;
    onprepare?.();
    // WebKit leaves a clicked button unfocused; the keys of the open list go to the face.
    button.focus();
    const r = button.getBoundingClientRect();
    active = items.findIndex((item) => item.option?.value === value);
    if (!pickable(active)) active = step(-1, 1);
    // The whole list when the window has room below the face, else it scrolls in what is left.
    open = { left: r.left, top: r.bottom, room: Math.max(window.innerHeight - r.bottom - GAP, r.height * 4) };
    await tick();
    if (active >= 0) document.getElementById(items[active].id)?.scrollIntoView?.({ block: 'nearest' });
  }

  function close() {
    open = null;
    active = -1;
  }

  /** The next pickable row from `from` in direction `dir`, wrapping; `from` itself when none other. */
  function step(from: number, dir: 1 | -1): number {
    const n = items.length;
    for (let k = 1; k <= n; k++) {
      const i = (((from + dir * k) % n) + n) % n;
      if (pickable(i)) return i;
    }
    return from;
  }

  function pick(item: Item) {
    close();
    button?.focus();
    const o = item.option;
    if (o && !o.disabled && o.value !== value) onchange?.(o.value);
  }

  async function move(to: number) {
    active = to;
    await tick();
    if (to >= 0) document.getElementById(items[to].id)?.scrollIntoView?.({ block: 'nearest' });
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    if (!open) {
      if (e.key === 'Enter' || e.key === ' ' || e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        void show();
      }
      return;
    }
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === 'Tab') {
      close();
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      void move(step(active, e.key === 'ArrowDown' ? 1 : -1));
    } else if (e.key === 'Home' || e.key === 'End') {
      e.preventDefault();
      void move(e.key === 'Home' ? step(-1, 1) : step(items.length, -1));
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      if (pickable(active)) pick(items[active]);
    } else if (e.key.length === 1 && e.key !== ' ') {
      // Type-ahead: the next option whose label starts with the letter.
      const letter = e.key.toLowerCase();
      const n = items.length;
      for (let k = 1; k <= n; k++) {
        const i = (active + k + n) % n;
        if (pickable(i) && items[i].label.toLowerCase().startsWith(letter)) {
          void move(i);
          break;
        }
      }
    }
  }

  function onWindowPointer(e: PointerEvent) {
    const target = e.target as Node;
    if (open && !button?.contains(target) && !document.getElementById(`${uid}-list`)?.contains(target)) close();
  }
</script>

<svelte:window onpointerdown={onWindowPointer} onresize={close} onblur={close} />

<button
  type="button"
  class={['pop', 'pop-btn', size === 'lg' && 'lg']}
  bind:this={button}
  data-testid={testid}
  data-value={value}
  {disabled}
  aria-label={label}
  title={face}
  aria-haspopup="listbox"
  aria-expanded={open !== null}
  aria-controls={open ? `${uid}-list` : undefined}
  aria-activedescendant={open && active >= 0 ? items[active]?.id : undefined}
  onclick={() => (open ? close() : void show())}
  onpointerenter={onprepare}
  onfocus={onprepare}
  {onkeydown}
>
  <span class="face">{face}</span>
  <span class="chev" aria-hidden="true"><Icon name="chevrons-up-down" size={10} /></span>
</button>

{#if open}
  <div class="pop-list" id="{uid}-list" style:left="{open.left}px" style:top="{open.top}px" style:max-block-size="{open.room}px">
    <Menu inline fit {items} {active} {label} testid={testid ? `${testid}-menu` : undefined} onpick={pick} />
  </div>
{/if}

<style>
  .pop-btn {
    min-inline-size: 0;
  }
  .face {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* Drops under the face, over the content; the list reads in the interface font and colour whatever
     the face's (a method colour, mono). */
  .pop-list {
    position: fixed;
    z-index: var(--z-menu);
    margin-block-start: var(--s05);
    color: var(--fg);
    font-family: var(--font);
    font-weight: var(--fw-regular);
  }
</style>
