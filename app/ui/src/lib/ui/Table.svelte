<script lang="ts">
  // A data table (`.tbl`): striped rows, accent selection (`tr.on`), checkbox cells (`td.cc`). The
  // caller gives the `thead` / `tbody`; extra attributes go on the table.
  import type { Snippet } from 'svelte';
  import type { HTMLTableAttributes } from 'svelte/elements';

  let { testid, children, ...rest }: { testid?: string; children: Snippet } & Omit<HTMLTableAttributes, 'children'> = $props();
</script>

<table class="tbl" data-table data-testid={testid} {...rest}>
  {@render children()}
</table>
