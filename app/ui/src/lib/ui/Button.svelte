<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';

  type Variant = 'normal' | 'default' | 'danger' | 'plain' | 'link' | 'icon';

  interface Props extends Omit<HTMLButtonAttributes, 'class' | 'children'> {
    variant?: Variant;
    size?: 'sm' | 'md' | 'lg';
    testid?: string;
    children: Snippet;
  }

  let { variant = 'normal', size = 'md', type = 'button', title, testid, children, ...rest }: Props = $props();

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
  data-testid={testid}
  class={['btn', VARIANT_CLASS[variant], SIZE_CLASS[size]]}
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
  .btn.link:hover {
    background: none;
    text-decoration: underline;
  }
</style>
