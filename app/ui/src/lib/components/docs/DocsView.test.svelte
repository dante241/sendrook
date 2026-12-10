<script lang="ts">
  // The parts of the docs view as the window lays them out (navigation in the sidebar, the toolbar
  // controls, the content area), mounted together for component tests.
  import CollectionDocs from './CollectionDocs.svelte';
  import DocsActions from './DocsActions.svelte';
  import DocsNav from './DocsNav.svelte';

  let {
    collectionId,
    unsaved,
    onopenrequest,
    onopenexample,
  }: {
    collectionId: string;
    unsaved: Set<string>;
    onopenrequest: (id: string) => void;
    onopenexample: (id: string, requestId: string) => void;
  } = $props();
</script>

<div data-testid="docs-window">
  <DocsNav {onopenexample} />
  <DocsActions />
  <CollectionDocs {collectionId} {unsaved} {onopenrequest} {onopenexample} />
</div>
