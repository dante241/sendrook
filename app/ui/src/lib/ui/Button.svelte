<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';

  type Variant = 'normal' | 'default' | 'danger' | 'plain' | 'link' | 'icon';

  interface Props extends Omit<HTMLButtonAttributes, 'class' | 'children'> {
    variant?: Variant;
    size?: 'sm' | 'md' | 'lg';
    testid?: string;
    /** A footer button at the narrower minimum width (a short Cancel / Send pair). */
    narrow?: boolean;
    /** A link inside a line of text (a status bar, a hint) in that text's size rather than the button size. */
    inline?: boolean;
    /**
     * An option that stays on or off beside other options (regular expression, match case): a checkbox in
     * button form, so several sit side by side without forming a mode switch.
     */
    checked?: boolean;
    children: Snippet;
  }

  let { variant = 'normal', size = 'md', narrow = false, inline = false, checked, type = 'button', title, testid, children, ...rest }: Props =
    $props();

  /** `default` is the window's default action (accent fill); the others keep their own name. */
  const VARIANT_CLASS: Record<Variant, string | null> = {
    normal: null,
    default: 'def',
    danger: 'danger',
    plain: 'plain',
    link: 'link',
    icon: 'icon',
  };
  const SIZE_CLASS = { sm: 'sm', md: null, lg: 'lg' } as const;
</script>

<!-- An icon-only button has no text, so its title doubles as its accessible name. -->
<button
  {...rest}
  {type}
  {title}
  aria-label={variant === 'icon' ? (rest['aria-label'] ?? title) : rest['aria-label']}
  role={checked === undefined ? rest.role : 'checkbox'}
  aria-checked={checked}
  data-testid={testid}
  class={['btn', VARIANT_CLASS[variant], SIZE_CLASS[size], narrow && 'narrow', inline && 'inline']}
>
  {@render children()}
</button>

<style>
  /* A text link in button form: no bezel, link colour. */
  .btn.link {
    height: auto;
    padding: 0;
    background: none;
    box-shadow: none;
    color: var(--link);
  }
  .btn.inline {
    font-size: inherit;
  }
  .btn.link:hover {
    background: none;
    text-decoration: underline;
  }
  /* An option that is on. */
  .btn[aria-checked='true'] {
    background: var(--accent-soft);
    color: var(--link);
  }
</style>
