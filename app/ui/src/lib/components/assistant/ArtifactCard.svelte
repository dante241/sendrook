<script lang="ts">
  import type { AiArtifact_Serialize, Assertion_Serialize, Id, Request_Serialize, RequestEdit_Deserialize } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo, ipc, newTabId } from '../../ipc';
  import { notify } from '../../stores/notify';
  import { tabs } from '../../stores/tabs';
  import { workspace } from '../../stores/workspace';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import StatusPill from '../../ui/StatusPill.svelte';
  import Table from '../../ui/Table.svelte';

  // One artifact of an answer as the engine checked it: suggested assertions (with their dry-run result on
  // the response), a request (its cURL) or a test script, with the actions that apply it to request
  // `requestId`. Applying goes through the existing draft commands; a request opens as an unsaved draft and
  // is never sent. An artifact with problems shows them and its raw text, and cannot be applied.
  let { artifact, requestId }: { artifact: AiArtifact_Serialize; requestId: Id | null } = $props();

  const usable = $derived(artifact.problems.length === 0);

  function targetText(a: Assertion_Serialize): string {
    const target = a.target;
    if (target.kind === 'status') return t('assertions-target-status');
    if (target.kind === 'response_time') return t('assertions-target-response-time');
    return target.kind === 'header' ? target.name : target.path;
  }

  function opText(a: Assertion_Serialize): string {
    return a.target.kind === 'schema' || a.target.kind === 'openapi' ? t('assertions-op-valid') : t(`assertions-op-${a.op}`);
  }

  /** The draft edit lands outside the editor: its tab reloads so the editor shows (and keeps) it. `reload`
   *  passes over dirty tabs, so the tab is marked clean for it and then takes the edited draft's state; the
   *  engine's draft already holds every edit the editor committed. */
  async function edit(id: Id, change: (request: Request_Serialize) => RequestEdit_Deserialize) {
    try {
      const { request } = await ipc.call('request_get', { id });
      const draft = await ipc.call('request_edit', { id, edit: change(request) });
      tabs.markDirty(id, false);
      tabs.reload([id]);
      tabs.markDirty(id, draft.dirty);
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  function addAssertions(id: Id) {
    void edit(id, (r) => ({ Assertions: [...(r.assertions ?? []), ...artifact.assertions] }));
  }

  function addTest(id: Id, code: string) {
    void edit(id, (r) => {
      const scripts = r.scripts ?? {};
      const old = scripts.post_response ?? '';
      return { Scripts: { ...scripts, post_response: old ? `${old}\n${code}` : code } };
    });
  }

  /** The collection or folder of the asking request: where a saved draft would go by default. */
  function parentOf(id: Id | null): Id | null {
    const ref = id ? workspace.parentFor(id) : null;
    if (!ref || ref === 'Workspace') return null;
    return 'Collection' in ref ? ref.Collection! : ref.Folder!;
  }

  async function openDraft() {
    if (!artifact.request) return;
    const parent = parentOf(requestId);
    try {
      const draft = await ipc.call('ai_open_request', { request: artifact.request, parent });
      tabs.openUnsaved(newTabId(), draft.request.id, draft.request.name, parent);
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(artifact.copy_text);
    } catch (e) {
      notify.error(errorInfo(e));
    }
  }
</script>

<div class="artifact" data-testid="assistant-artifact" data-kind={artifact.kind}>
  {#if !usable}
    {#each artifact.problems as p, i (i)}
      <p class="problem" role="alert" data-testid="assistant-artifact-problem" data-code={p.code}>{tCode(p.code, p.args)}</p>
    {/each}
    <Card><pre class="code raw" data-selectable>{artifact.raw}</pre></Card>
  {:else if artifact.kind === 'assertions'}
    <Card>
      <Table hover={false}>
        <colgroup>
          <col class="third" />
          <col class="third" />
          <col />
        </colgroup>
        <thead class="visually-hidden">
          <tr>
            <th>{t('assistant-col-target')}</th>
            <th>{t('assistant-col-op')}</th>
            <th>{t('assistant-col-expected')}</th>
          </tr>
        </thead>
        <tbody>
          {#each artifact.assertions as a, i (i)}
            {@const result = artifact.results[i]}
            <tr data-testid="assistant-artifact-row" data-passed={result ? String(result.passed) : undefined}>
              <td class={[a.target.kind !== 'status' && a.target.kind !== 'response_time' && 'mono']}>{targetText(a)}</td>
              <td class="mono">{opText(a)}</td>
              <td>
                <span class="expected">
                  <span class="mono value" data-testid="assistant-artifact-expected" title={a.expected}>{a.expected}</span>
                  {#if result}
                    <span class="verdict">
                      <StatusPill tone={result.passed ? 'ok' : 'err'}
                        >{result.passed ? t('assistant-check-pass') : t('assistant-check-fail')}</StatusPill
                      >
                    </span>
                  {:else}
                    <span class="unchecked" data-testid="assistant-artifact-unchecked" title={t('assistant-check-none')}
                      >{t('assistant-check-none')}</span
                    >
                  {/if}
                </span>
              </td>
            </tr>
          {/each}
        </tbody>
      </Table>
    </Card>
  {:else}
    <Card><pre class="code raw" data-selectable>{artifact.kind === 'test' ? (artifact.script ?? artifact.copy_text) : artifact.copy_text}</pre></Card>
  {/if}
  <div class="actions">
    {#if usable && requestId && artifact.kind === 'assertions'}
      {@const id = requestId}
      <Button variant="default" testid="assistant-artifact-add" onclick={() => addAssertions(id)}>{t('assistant-add-request')}</Button>
    {:else if usable && artifact.kind === 'request' && artifact.request}
      <Button variant="default" testid="assistant-artifact-open" onclick={() => void openDraft()}>{t('assistant-open-draft')}</Button>
    {:else if usable && requestId && artifact.kind === 'test' && artifact.script}
      {@const id = requestId}
      {@const code = artifact.script}
      <Button variant="default" testid="assistant-artifact-add-tests" onclick={() => addTest(id, code)}>{t('assistant-add-tests')}</Button>
    {/if}
    <Button testid="assistant-artifact-copy" onclick={() => void copy()}>{t('assistant-copy')}</Button>
  </div>
</div>

<style>
  .artifact {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
  }
  /* Target, check and expected keep equal thirds. The verdict ends the last third at its own width, so the
     longest Pass / Fail label of any language ("Không đạt") is never cut: the expected value gives way and
     ends in an ellipsis. A row the dry run did not evaluate says so in muted text, which also gives way. */
  .third {
    inline-size: calc(100% / 3);
  }
  .expected {
    display: flex;
    align-items: center;
    gap: var(--s05);
  }
  .value {
    flex: 1 1 0;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .verdict {
    flex: none;
    display: flex;
  }
  .unchecked {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  .raw {
    margin: 0;
    padding: var(--s2) calc(var(--s1) * 2.5);
    max-block-size: calc(var(--s5) * 8);
    overflow: auto;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .problem {
    margin: 0;
    color: var(--err);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s15);
  }
</style>
