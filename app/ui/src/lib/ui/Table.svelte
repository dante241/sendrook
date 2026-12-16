<script lang="ts">
  // A data table (`.tbl`): striped rows, accent selection (`tr.on`), checkbox cells (`td.cc`). The
  // caller gives the `thead` / `tbody`; extra attributes go on the table. `stripes="marked"` stripes
  // the rows the caller marks `.alt` instead of every even row, for rows split over several `tbody`.
  // `hover={false}`: read-only rows that do not tint under the pointer.
  import type { Snippet } from 'svelte';
  import type { HTMLTableAttributes } from 'svelte/elements';

  let {
    testid,
    stripes = 'even',
    hover = true,
    children,
    ...rest
  }: { testid?: string; stripes?: 'even' | 'marked'; hover?: boolean; children: Snippet } & Omit<HTMLTableAttributes, 'children'> =
    $props();
</script>

<table class={['tbl', stripes === 'marked' && 'marked', !hover && 'still']} data-table data-testid={testid} {...rest}>
  {@render children()}
</table>
