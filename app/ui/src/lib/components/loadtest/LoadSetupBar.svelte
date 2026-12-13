<script lang="ts">
  // The setup bar: Virtual users, Target req/s, Duration and Ramp-up as typed (the engine parses and
  // checks them), the Environment pop-up, and on the right the warning that the target is not this
  // machine. A setup error is drawn on the field it names, with its translated message.
  import { t, tCode } from '../../i18n';
  import { loadtest, NO_ENV, type SetupField } from '../../stores/loadtest';
  import PopUp from '../../ui/PopUp.svelte';
  import TextField from '../../ui/TextField.svelte';

  const FIELDS: { field: SetupField; key: string; unit?: string }[] = [
    { field: 'vus', key: 'loadtest-setup-vus' },
    { field: 'rps', key: 'loadtest-setup-rps', unit: 'loadtest-setup-rps-unit' },
    { field: 'duration', key: 'loadtest-setup-duration' },
    { field: 'ramp_up', key: 'loadtest-setup-ramp-up' },
  ];

  const envOptions = $derived([
    ...$loadtest.environments.map((e) => ({ value: e.id, label: e.name })),
    { value: NO_ENV, label: t('loadtest-env-none') },
  ]);

  function help(field: SetupField): string | undefined {
    const e = $loadtest.fieldError;
    return e?.field === field ? tCode(e.error.code, e.error.detail) : undefined;
  }
</script>

<div class="bar setup">
  {#each FIELDS as f (f.field)}
    {@const message = help(f.field)}
    <label class="item">
      <span class="cap">{t(f.key)}</span>
      <span class={['input-box', f.field]}>
        <TextField
          mono
          value={$loadtest.setup[f.field]}
          invalid={message !== undefined}
          help={message}
          disabled={$loadtest.running}
          testid="loadtest-field-{f.field}"
          oninput={(e) => loadtest.setField(f.field, e.currentTarget.value)}
        />
      </span>
      {#if f.unit}<span class="cap">{t(f.unit)}</span>{/if}
    </label>
  {/each}
  <label class="item">
    <span class="cap">{t('loadtest-setup-env')}</span>
    <PopUp
      value={$loadtest.environment}
      options={envOptions}
      aria-label={t('loadtest-setup-env')}
      disabled={$loadtest.running}
      onchange={(v) => loadtest.setEnvironment(v)}
    />
  </label>
  <span class="sp"></span>
  {#if $loadtest.remote}
    <span class="st warn remote" data-testid="loadtest-remote">{t('loadtest-remote-warning')}</span>
  {/if}
</div>

<style>
  .setup {
    block-size: auto;
    min-block-size: calc(var(--s1) * 11);
    flex-wrap: wrap;
    gap: calc(var(--s1) * 2) calc(var(--s1) * 3.5);
    padding-block: var(--s15);
  }
  .item {
    display: inline-flex;
    align-items: center;
    gap: calc(var(--s1) * 3.5);
  }
  .input-box {
    display: inline-flex;
    position: relative;
    inline-size: calc(var(--s1) * 13.5);
  }
  .input-box.rps {
    inline-size: calc(var(--s1) * 16);
  }
  .input-box > :global(input),
  .input-box > :global(.field) {
    inline-size: 100%;
  }
  /* The message hangs under its field without pushing the bar taller. */
  .input-box :global(.help) {
    position: absolute;
    inset-block-start: 100%;
    inset-inline-start: 0;
    z-index: var(--z-menu);
    white-space: nowrap;
    padding: var(--s05) var(--s15);
    border-radius: var(--r-sm);
    background: var(--bg);
    box-shadow: var(--sh-pop);
  }
  .remote {
    font-weight: var(--fw-medium);
  }
</style>
