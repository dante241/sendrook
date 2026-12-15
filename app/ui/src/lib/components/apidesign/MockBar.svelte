<script lang="ts">
  // The mock bar of the open spec: its switch starts the spec's mock (saving one the first time) and
  // stops it; then the mock's address (live while it runs, the saved port while stopped) and where it
  // answers from, or the last failed action in its place. A saved mock shows its latency and error
  // rate, saved 300 ms after the last valid edit whether it runs or not; an invalid value stays in the
  // field, marked, and is not saved.
  import { t, tCode } from '../../i18n';
  import { current } from '../../stores/apidesign';
  import { barErrors, mockFor, setKnobs, toggleMock } from '../../stores/mock';
  import Switch from '../../ui/Switch.svelte';
  import TextField from '../../ui/TextField.svelte';

  const LATENCY_MAX_MS = 60000;
  const WHOLE = /^\d+$/;
  const DECIMAL = /^\d+(\.\d+)?$/;

  const path = $derived($current?.path ?? null);
  const name = $derived(path?.split('/').at(-1) ?? '');
  const rowStore = $derived(mockFor(path));
  const row = $derived($rowStore);
  const running = $derived(row?.info != null);
  const error = $derived(path === null ? undefined : $barErrors.get(path));
  const url = $derived(row ? (row.info?.url ?? `http://127.0.0.1:${row.saved.port}`) : null);
  const source = $derived(row?.info ? t('apidesign-mock-source', { examples: String(row.info.examples) }) : null);

  // The fields hold what was typed; they take the saved knobs again only when another mock shows.
  let latency = $state('');
  let rate = $state('');
  let shownId: string | null = null;
  $effect.pre(() => {
    const id = row?.saved.id ?? null;
    if (id === shownId) return;
    shownId = id;
    latency = row ? String(row.saved.knobs.latency_ms) : '';
    rate = row ? String(row.saved.knobs.error_rate ?? 0) : '';
  });

  const latencyOk = $derived(WHOLE.test(latency) && Number(latency) <= LATENCY_MAX_MS);
  const rateOk = $derived(DECIMAL.test(rate) && Number(rate) <= 100);

  const latencyId = $props.id();
  const rateId = `${latencyId}-rate`;

  function toggle(e: MouseEvent) {
    // The switch shows the mock's state, never the click: it flips once the engine answers.
    e.preventDefault();
    if (path !== null) void toggleMock(path);
  }

  function saveKnobs() {
    if (!row || !latencyOk || !rateOk) return;
    setKnobs(row.saved.id, { latency_ms: Number(latency), error_rate: Number(rate) });
  }
</script>

{#if path !== null}
  <div class="bar mock" data-testid="mock-bar">
    <Switch
      checked={running}
      aria-checked={running}
      label={t('apidesign-mock-toggle', { name })}
      testid="mock-toggle"
      onclick={toggle}
    />
    <span class="what">
      <b>{t('apidesign-mock-server')}</b>
      {#if url}<span class="mono" data-testid="mock-url">{url}</span>{/if}
    </span>
    {#if error}
      {@const message = tCode(error.code, { message: error.message, ...error.detail })}
      <span class="cap err" role="alert" title={message} data-testid="mock-bar-error" data-code={error.code}>{message}</span>
    {:else if source}
      <span class="cap src" title={source} data-testid="mock-source">{source}</span>
    {/if}
    <span class="sp"></span>
    {#if row}
      <span class="knob">
        <label class="cap" for={latencyId}>{t('apidesign-mock-latency')}</label>
        <span class="input-box latency">
          <TextField
            mono
            id={latencyId}
            bind:value={latency}
            invalid={!latencyOk}
            help={latencyOk ? undefined : t('apidesign-mock-invalid-latency')}
            inputmode="numeric"
            testid="mock-latency"
            oninput={(e) => {
              latency = e.currentTarget.value;
              saveKnobs();
            }}
          />
        </span>
        <span class="cap">{t('apidesign-mock-ms')}</span>
      </span>
      <span class="knob">
        <label class="cap" for={rateId}>{t('apidesign-mock-error-rate')}</label>
        <span class="input-box rate">
          <TextField
            mono
            id={rateId}
            bind:value={rate}
            invalid={!rateOk}
            help={rateOk ? undefined : t('apidesign-mock-invalid-error-rate')}
            inputmode="decimal"
            testid="mock-error-rate"
            oninput={(e) => {
              rate = e.currentTarget.value;
              saveKnobs();
            }}
          />
        </span>
        <span class="cap">{t('apidesign-mock-percent')}</span>
      </span>
    {/if}
  </div>
{/if}

<style>
  .mock {
    block-size: calc(var(--s1) * 10);
    gap: var(--s3);
    background: var(--bg-2);
  }
  .what {
    flex: none;
    white-space: nowrap;
  }
  .what b {
    font-weight: var(--fw-semibold);
  }
  /* The caption and the error give way first: cut with an ellipsis, the whole sentence in the title. */
  .src,
  .err {
    flex: 0 1 auto;
    min-inline-size: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .err {
    color: var(--err);
  }
  .knob {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: var(--s15);
  }
  .input-box {
    display: inline-flex;
    position: relative;
  }
  .input-box.latency {
    inline-size: calc(var(--s1) * 15);
  }
  .input-box.rate {
    inline-size: calc(var(--s1) * 11.5);
  }
  .input-box > :global(input),
  .input-box > :global(.field) {
    inline-size: 100%;
  }
  /* The message hangs under its field without pushing the bar taller. */
  .input-box :global(.help) {
    position: absolute;
    inset-block-start: 100%;
    inset-inline-end: 0;
    z-index: var(--z-menu);
    white-space: nowrap;
    padding: var(--s05) var(--s15);
    border-radius: var(--r-sm);
    background: var(--bg);
    box-shadow: var(--sh-pop);
  }
</style>
