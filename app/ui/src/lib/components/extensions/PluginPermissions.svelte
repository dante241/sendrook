<script lang="ts">
  // What a plugin may do: one row per permission its manifest declares (network with its host globs,
  // variables with its prefix, secrets with the manifest's reason). A new plugin's card stands out with
  // every declared permission ticked except secrets, and Don’t Enable / Approve and Enable send the
  // ticks; otherwise each tick change is saved at once.
  import type { PluginGrants, PluginInfo } from '../../bindings';
  import { t } from '../../i18n';
  import { approvePlugin, setPluginEnabled, setPluginGrants } from '../../stores/plugins';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import Check from '../../ui/Check.svelte';
  import FormRow from '../../ui/FormRow.svelte';

  let { info }: { info: PluginInfo } = $props();

  const id = $derived(info.installed.id);
  const isNew = $derived(info.installed.status === 'new');
  const perms = $derived(info.manifest.permissions ?? {});
  /** The ticks shown: a new plugin's defaults until it is approved, else what it was granted. */
  let ticks = $derived<PluginGrants>(
    isNew ? { network: info.requested.network, variables: info.requested.variables, secrets: false } : { ...info.installed.grants },
  );
  let approveButton: HTMLElement | undefined;

  /** Moves focus to Approve and Enable (a new plugin's Switch turned on). */
  export function focusApprove(): void {
    approveButton?.focus();
  }

  function set(key: keyof PluginGrants, on: boolean) {
    ticks = { ...ticks, [key]: on };
    if (!isNew) void setPluginGrants(id, ticks);
  }
</script>

{#snippet perm(key: keyof PluginGrants, title: string, caption: string, mono: string | null)}
  <label class="frow perm" data-testid="ext-plugin-perm-{key}">
    <Check checked={ticks[key]} onchange={(e) => set(key, e.currentTarget.checked)} />
    <span class="l">
      <span>{title}</span>
      <!-- A caption that is only code (the network hosts) is set in mono as a whole, as the artboard does. -->
      {#if caption}
        <small>{caption}{#if mono}{' '}<span class="mono">{mono}</span>{/if}</small>
      {:else}
        <small class="mono">{mono}</small>
      {/if}
    </span>
  </label>
{/snippet}

{#if isNew || perms.network || perms.variables || perms.secrets}
  <Card testid="ext-plugin-permissions" attention={isNew}>
    <FormRow heading label={t('extensions-plugin-asks')} hint={t('extensions-plugin-asks-caption')} />
    {#if perms.network}
      {@render perm('network', t('extensions-plugin-network'), '', perms.network.hosts.join(', '))}
    {/if}
    {#if perms.variables}
      {@render perm('variables', t('extensions-plugin-variables'), t('extensions-plugin-variables-caption'), `${perms.variables.prefix}.`)}
    {/if}
    {#if perms.secrets}
      {@render perm('secrets', t('extensions-plugin-secrets'), perms.secrets.reason || t('extensions-plugin-secrets-caption'), null)}
    {/if}
    {#if isNew}
      <div class="frow acts">
        <Button testid="ext-plugin-decline" onclick={() => setPluginEnabled(id, false)}>{t('extensions-plugin-decline')}</Button>
        <Button variant="default" testid="ext-plugin-approve" {@attach (el: HTMLElement) => void (approveButton = el)} onclick={() => approvePlugin(id, ticks)}>
          {t('extensions-plugin-approve')}
        </Button>
      </div>
    {/if}
  </Card>
{/if}

<style>
  .perm {
    flex-wrap: nowrap;
    cursor: default;
  }
  .perm .l small {
    overflow-wrap: anywhere;
  }
  .acts {
    justify-content: flex-end;
    gap: calc(var(--s1) * 2.5);
  }
</style>
