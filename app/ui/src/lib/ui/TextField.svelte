<script lang="ts">
  import type { HTMLInputAttributes, HTMLTextareaAttributes } from 'svelte/elements';

  interface Props extends Omit<HTMLInputAttributes, 'class' | 'value' | 'size'> {
    value: string;
    /** Marks the field in error (red ring, `aria-invalid`); the help text then reads as the error. */
    invalid?: boolean;
    /** Text under the field, already translated. */
    help?: string;
    mono?: boolean;
    size?: 'md' | 'lg';
    testid?: string;
    /** A `<textarea>` with the same look and states; Enter adds a line. */
    multiline?: boolean;
    /** Visible lines of a multiline field. */
    rows?: number;
  }

  let { value = $bindable(), invalid = false, help, mono = false, size = 'md', testid, multiline = false, rows, ...rest }: Props = $props();

  const helpId = $props.id();
  const classes = $derived(['input', invalid && 'err', mono && 'mono', size === 'lg' && 'lg']);
</script>

{#snippet field()}
  {#if multiline}
    <textarea
      {...rest as HTMLTextareaAttributes}
      bind:value
      {rows}
      data-testid={testid}
      aria-invalid={invalid ? 'true' : undefined}
      aria-describedby={help ? helpId : undefined}
      class={classes}
    ></textarea>
  {:else}
    <input
      {...rest}
      bind:value
      data-testid={testid}
      aria-invalid={invalid ? 'true' : undefined}
      aria-describedby={help ? helpId : undefined}
      class={classes}
    />
  {/if}
{/snippet}

{#if help}
  <span class="field">
    {@render field()}
    <span id={helpId} class={['help', invalid && 'err']}>{help}</span>
  </span>
{:else}
  {@render field()}
{/if}
