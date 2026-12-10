<script lang="ts">
  // An icon button of the toolbar; its label is the tooltip and the accessible name.
  import Icon from './Icon.svelte';
  import type { IconName } from './icons';

  interface Props {
    icon: IconName;
    /** Already translated. */
    label: string;
    onclick: () => void;
    disabled?: boolean;
    pressed?: boolean;
    /** Opens a `Menu` list: whether it is open now. */
    expanded?: boolean;
    testid?: string;
  }

  let { icon, label, onclick, disabled = false, pressed, expanded, testid }: Props = $props();
</script>

<button
  type="button"
  class="tb"
  title={label}
  aria-label={label}
  aria-pressed={pressed}
  aria-haspopup={expanded === undefined ? undefined : 'listbox'}
  aria-expanded={expanded}
  {disabled}
  data-testid={testid}
  {onclick}
>
  {#if icon}<Icon name={icon} />{/if}
</button>
