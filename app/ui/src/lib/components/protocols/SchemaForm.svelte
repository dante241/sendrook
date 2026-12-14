<script lang="ts">
  // The form of an MCP tool or prompt, built from its JSON Schema (`schema_json`): one row per property
  // with its name and `type · required · default N`, and a control by type: a text field for strings, a
  // number field for numbers and integers, a pop-up for an enum, a switch for a boolean and a JSON text
  // field for any other type. The default is the placeholder. `collect` gives the arguments as JSON text
  // (empty fields left out) or marks what is missing or invalid and gives null.
  import { untrack } from 'svelte';
  import { t } from '../../i18n';
  import PopUp from '../../ui/PopUp.svelte';
  import Switch from '../../ui/Switch.svelte';
  import TextField from '../../ui/TextField.svelte';

  interface Props {
    /** The JSON Schema object of the arguments. */
    schema: string | null;
    /** Arguments saved with the request (JSON text), filled in first. */
    initial?: string | null;
  }

  let { schema, initial = null }: Props = $props();

  type Kind = 'string' | 'number' | 'integer' | 'boolean' | 'enum' | 'json';
  interface Field {
    name: string;
    /** The schema's type as written, shown in the row. */
    type: string;
    kind: Kind;
    options: unknown[];
    required: boolean;
    /** The default as text, the placeholder; '' when none. */
    placeholder: string;
    hasDefault: boolean;
  }

  const PLAIN = new Set(['string', 'number', 'integer', 'boolean']);

  function parse<T>(text: string | null | undefined): T | null {
    try {
      return text ? (JSON.parse(text) as T) : null;
    } catch {
      return null;
    }
  }

  const textOf = (v: unknown) => (typeof v === 'string' ? v : JSON.stringify(v));

  const fields = $derived.by<Field[]>(() => {
    const root = parse<{ properties?: Record<string, Record<string, unknown>>; required?: string[] }>(schema);
    const required = new Set(root?.required ?? []);
    return Object.entries(root?.properties ?? {}).map(([name, prop]) => {
      const type = typeof prop.type === 'string' ? prop.type : Array.isArray(prop.enum) ? 'string' : 'json';
      const kind: Kind = Array.isArray(prop.enum) ? 'enum' : PLAIN.has(type) ? (type as Kind) : 'json';
      const hasDefault = prop.default !== undefined;
      return {
        name,
        type,
        kind,
        options: Array.isArray(prop.enum) ? prop.enum : [],
        required: required.has(name),
        placeholder: hasDefault ? textOf(prop.default) : '',
        hasDefault,
      };
    });
  });

  /** What each field holds: text for every kind but a boolean; a boolean left unset is not sent. */
  let values = $state<Record<string, string | boolean | undefined>>({});
  /** Why a field is invalid, translated. */
  let errors = $state<Record<string, string>>({});

  // The saved arguments, once per form (the owner keys the form by entry).
  const saved = untrack(() => parse<Record<string, unknown>>(initial));
  if (saved && typeof saved === 'object') {
    for (const [name, v] of Object.entries(saved)) values[name] = typeof v === 'boolean' ? v : textOf(v);
  }

  const label = (f: Field) =>
    [
      t('mcp-field-type', { type: f.type }),
      f.required && t('mcp-field-required'),
      f.hasDefault && t('mcp-field-default', { value: f.placeholder }),
    ]
      .filter(Boolean)
      .join(' · ');

  function set(name: string, v: string | boolean) {
    values[name] = v;
    if (errors[name]) delete errors[name];
  }

  /** The arguments as JSON text, or null after marking the fields that are missing or invalid. */
  export function collect(): string | null {
    const out: Record<string, unknown> = {};
    const found: Record<string, string> = {};
    for (const f of fields) {
      const v = values[f.name];
      if (v === undefined || v === '') {
        if (f.required) found[f.name] = t('mcp-field-missing');
        continue;
      }
      if (f.kind === 'boolean' || typeof v === 'boolean') out[f.name] = v;
      else if (f.kind === 'number' || f.kind === 'integer') {
        const n = Number(v);
        if (Number.isNaN(n)) found[f.name] = t('mcp-field-missing');
        else out[f.name] = n;
      } else if (f.kind === 'enum') out[f.name] = f.options.find((o) => textOf(o) === v) ?? v;
      else if (f.kind === 'json') {
        try {
          out[f.name] = JSON.parse(v);
        } catch {
          found[f.name] = t('mcp-field-json-invalid');
        }
      } else out[f.name] = v;
    }
    errors = found;
    return Object.keys(found).length ? null : JSON.stringify(out);
  }
</script>

<div class="form" data-testid="mcp-form">
  {#each fields as f (f.name)}
    {@const invalid = f.name in errors}
    {@const value = values[f.name]}
    <label class="prop">
      <span class="head">
        <span class="name mono">{f.name}</span>
        <span class="type">{label(f)}</span>
      </span>
      <span class="control">
        {#if f.kind === 'boolean'}
          <Switch
            checked={value === true}
            label={f.name}
            testid="mcp-field-{f.name}"
            aria-invalid={invalid ? 'true' : undefined}
            onchange={(e) => set(f.name, e.currentTarget.checked)}
          />
        {:else if f.kind === 'enum'}
          <span class="pick">
            <PopUp
              testid="mcp-field-{f.name}"
              aria-invalid={invalid ? 'true' : undefined}
              value={typeof value === 'string' ? value : ''}
              options={[{ value: '', label: f.placeholder }, ...f.options.map((o) => ({ value: textOf(o), label: textOf(o) }))]}
              onchange={(v) => set(f.name, v)}
            />
          </span>
        {:else if f.kind === 'json'}
          <textarea
            class={['input json mono', invalid && 'err']}
            data-testid="mcp-field-{f.name}"
            aria-invalid={invalid ? 'true' : undefined}
            placeholder={f.placeholder}
            spellcheck="false"
            rows="3"
            value={typeof value === 'string' ? value : ''}
            oninput={(e) => set(f.name, e.currentTarget.value)}
          ></textarea>
        {:else}
          <span class={['text', f.kind !== 'string' && 'num']}>
            <TextField
              testid="mcp-field-{f.name}"
              mono
              type={f.kind === 'string' ? 'text' : 'number'}
              step={f.kind === 'integer' ? '1' : 'any'}
              {invalid}
              placeholder={f.placeholder}
              spellcheck="false"
              autocomplete="off"
              value={typeof value === 'string' ? value : ''}
              oninput={(e) => set(f.name, e.currentTarget.value)}
            />
          </span>
        {/if}
        {#if invalid}<span class="error" role="alert">{errors[f.name]}</span>{/if}
      </span>
    </label>
  {/each}
</div>

<style>
  .form {
    display: flex;
    flex-direction: column;
    padding: var(--s1) var(--s3);
    border-radius: var(--r-md);
    background: var(--bg-2);
  }
  /* Name and type on the left, the control on the right; they stack when the column is narrow. */
  .prop {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s1) var(--s3);
    padding-block: var(--s2);
  }
  .prop + .prop {
    border-block-start: var(--hairline) solid var(--sep);
  }
  .head {
    display: flex;
    flex: 1 1 calc(var(--s5) * 5);
    flex-direction: column;
    min-inline-size: 0;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .type {
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  .control {
    display: flex;
    flex: 2 1 calc(var(--s5) * 8);
    flex-direction: column;
    align-items: flex-end;
    gap: var(--s1);
    min-inline-size: 0;
  }
  .text,
  .pick {
    display: grid;
    align-self: stretch;
  }
  .text.num {
    align-self: flex-end;
    inline-size: calc(var(--s5) * 3);
  }
  .json {
    align-self: stretch;
    resize: vertical;
  }
  .mono {
    font-family: var(--mono);
    font-size: var(--fs-mono);
  }
  .error {
    color: var(--err);
    font-size: var(--fs-small);
  }
</style>
