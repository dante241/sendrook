<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  interface Props extends Omit<HTMLInputAttributes, 'class' | 'value' | 'size'> {
    value: string;
    /** Marks the field in error (red ring, `aria-invalid`); the help text then reads as the error. */
    invalid?: boolean;
    /** Text under the field, already translated. */
    help?: string;
    mono?: boolean;
    size?: 'md' | 'lg';
    testid?: string;
  }

  let { value = $bindable(), invalid = false, help, mono = false, size = 'md', testid, ...rest }: Props = $props();

  const helpId = $props.id();
</script>

{#snippet field()}
  <input
    {...rest}
    bind:value
    data-testid={testid}
    aria-invalid={invalid ? 'true' : undefined}
    aria-describedby={help ? helpId : undefined}
    class={['input', invalid && 'err', mono && 'mono', size === 'lg' && 'lg']}
  />
{/snippet}

{#if help}
  <span class="field">
    {@render field()}
    <span id={helpId} class={['help', invalid && 'err']}>{help}</span>
  </span>
{:else}
  {@render field()}
{/if}
