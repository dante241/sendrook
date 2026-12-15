<script lang="ts" module>
  /** A kind was picked and the pane is swapping editors: the picker of the new editor takes the focus. */
  let refocus = false;
</script>

<script lang="ts">
  // The pop-up at the start of every request line: an HTTP request's method, any other request's kind.
  // One face, one width and one list everywhere: the HTTP methods (HTTP only), then every request kind
  // under "Change request type", the current kind marked. A picked kind shows on the face at once, while
  // the engine switches the request; the protocol editors start loading when the pointer or the focus
  // reaches the face, so the pane swaps editors without an empty frame.
  import { onMount, tick } from 'svelte';
  import type { RequestKind } from '../../bindings';
  import { t } from '../../i18n';
  import { kindLook } from '../../ui/method';
  import MenuPopUp from '../../ui/MenuPopUp.svelte';
  import { preloadEditors } from './index';
  import { requestKindChoices } from './kinds';

  interface Props {
    kind: RequestKind;
    /** HTTP: the methods listed before the kinds, already translated; `method` is the one on the face. */
    methods?: readonly { value: string; label: string; class?: string }[];
    method?: string;
    /** HTTP: a method was picked. */
    onmethod?: (value: string) => void;
    /** Switches the request to `kind`; the face shows it until this settles. */
    onkind: (kind: RequestKind) => Promise<unknown>;
    disabled?: boolean;
    testid: string;
  }

  let { kind, methods, method = '', onmethod, onkind, disabled = false, testid }: Props = $props();

  /** Prefix of a kind's value, so a kind never reads as a method. */
  const KIND = 'kind:';
  let pending = $state<RequestKind | null>(null);
  const shown = $derived(pending ?? kind);
  const httpFace = $derived(shown === 'http' && methods !== undefined);
  const value = $derived(httpFace ? method : `${KIND}${shown}`);
  const options = $derived.by(() => {
    const methodGroup = t('request-kind-picker-methods');
    const kindGroup = t('request-kind-picker-change');
    return [
      ...(methods ?? []).map((m) => ({ ...m, group: methodGroup })),
      ...requestKindChoices().map((k) => ({
        value: `${KIND}${k.value}`,
        label: k.label,
        face: k.short,
        group: kindGroup,
        current: k.value === shown,
      })),
    ];
  });
  const look = $derived(kindLook(shown, method).cls);
  let host = $state<HTMLElement>();

  let mounted = true;
  onMount(() => {
    if (refocus) {
      refocus = false;
      // After this update lands in the document (the pane commits the swapped editor in one go).
      void tick().then(() => host?.querySelector('button')?.focus());
    }
    return () => (mounted = false);
  });

  async function pick(next: string) {
    if (!next.startsWith(KIND)) {
      onmethod?.(next);
      return;
    }
    const target = next.slice(KIND.length) as RequestKind;
    if (target === shown) return;
    pending = target;
    refocus = true;
    try {
      await onkind(target);
    } finally {
      if (pending === target) pending = null;
    }
    // Once the pane has updated: still on show, the editor did not swap (the same editor shows the new
    // kind, or the switch failed), so no other picker takes the focus.
    await tick();
    if (mounted) refocus = false;
  }
</script>

<span class={['kind-picker', look]} bind:this={host}>
  <MenuPopUp
    {testid}
    {value}
    {options}
    size="lg"
    {disabled}
    label={t(methods ? 'editor-method' : 'ctx-request-kind')}
    onprepare={preloadEditors}
    onchange={(next) => void pick(next)}
  />
</span>

<style>
  /* One width for every face (GET, OPTIONS, GQL, Socket.IO; the font is set here, so `ch` in the token
     measures the face's characters), so the URL field never moves with the label. */
  .kind-picker {
    display: flex;
    flex: none;
    inline-size: var(--w-kind-face);
    font-family: var(--mono);
    font-size: var(--fs-mono);
    font-weight: var(--fw-semibold);
  }
  /* The face in the request's colour; the list it opens keeps the menu's own colours. */
  .kind-picker > :global(.pop-btn) {
    flex: 1;
    color: inherit;
    border-radius: var(--r-inset);
  }
</style>
