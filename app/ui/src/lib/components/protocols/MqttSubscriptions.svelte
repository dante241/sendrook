<script lang="ts">
  // The Subscriptions of an MQTT request: each topic filter with its QoS and a remove button, then a
  // filter field, its QoS and Subscribe. A change saves the request's subscriptions; while the session
  // is live it also subscribes or unsubscribes there. The engine judges the filter
  // (`mqtt.filter_invalid`), the list does not.
  import type { MqttSubscription } from '../../bindings';
  import { t, tCode } from '../../i18n';
  import { errorInfo } from '../../ipc';
  import { subscribe, unsubscribe } from '../../stores/session';
  import Button from '../../ui/Button.svelte';
  import Card from '../../ui/Card.svelte';
  import Icon from '../../ui/Icon.svelte';
  import PopUp from '../../ui/PopUp.svelte';
  import TextField from '../../ui/TextField.svelte';

  interface Props {
    tabId: string;
    subscriptions: readonly MqttSubscription[];
    /** Whether the session is open, so changes go to the broker too. */
    live: boolean;
    /** Saves the request's subscriptions. */
    onchange: (subscriptions: MqttSubscription[]) => void;
  }

  let { tabId, subscriptions, live, onchange }: Props = $props();

  const uid = $props.id();
  type Qos = '0' | '1' | '2';
  const QOS = $derived((['0', '1', '2'] as const).map((value) => ({ value, label: t(`mqtt-qos-${value}`) })));

  let filter = $state('');
  let qos = $state<Qos>('0');
  let error = $state('');

  function fail(e: unknown) {
    const info = errorInfo(e);
    error = tCode(info.code, { message: info.message, ...info.detail });
  }

  async function add() {
    const next = filter.trim();
    if (!next) return;
    const sub = { filter: next, qos: Number(qos) };
    // Subscribing a filter again replaces its QoS, as the broker does.
    const at = subscriptions.findIndex((s) => s.filter === next);
    onchange(at < 0 ? [...subscriptions, sub] : subscriptions.map((s, i) => (i === at ? sub : s)));
    filter = '';
    error = '';
    if (!live) return;
    try {
      await subscribe(tabId, sub);
    } catch (e) {
      fail(e);
    }
  }

  async function remove(at: number) {
    const gone = subscriptions[at];
    onchange(subscriptions.filter((_, i) => i !== at));
    error = '';
    if (!live) return;
    try {
      await unsubscribe(tabId, gone.filter);
    } catch (e) {
      fail(e);
    }
  }

  function onkey(e: KeyboardEvent) {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    void add();
  }
</script>

<section class="subs" data-testid="mqtt-subscriptions" aria-labelledby="{uid}-title">
  <h3 id="{uid}-title">{t('mqtt-subscriptions')}</h3>
  <Card>
    {#if subscriptions.length}
      <ul aria-labelledby="{uid}-title">
        {#each subscriptions as sub, i}
          <li data-testid="mqtt-subscription" title={sub.filter}>
            <span class="filter mono">{sub.filter}</span>
            <span class="qos" data-testid="mqtt-subscription-qos">{t('realtime-log-qos', { qos: sub.qos ?? 0 })}</span>
            <Button
              variant="icon"
              size="sm"
              testid="mqtt-subscription-remove"
              aria-label={`${t('mqtt-unsubscribe')} ${sub.filter}`}
              title={t('mqtt-unsubscribe')}
              onclick={() => void remove(i)}><Icon name="x" size={12} /></Button
            >
          </li>
        {/each}
      </ul>
    {/if}
    <div class="add">
      <span class="entry">
        <TextField
          testid="mqtt-filter-input"
          mono
          spellcheck="false"
          autocomplete="off"
          placeholder={t('mqtt-filter-placeholder')}
          aria-label={t('mqtt-filter-placeholder')}
          bind:value={filter}
          oninput={() => (error = '')}
          onkeydown={onkey}
        />
      </span>
      <PopUp testid="mqtt-filter-qos" options={QOS} bind:value={qos} aria-label={t('mqtt-qos')} />
      <Button testid="mqtt-subscribe" disabled={filter.trim() === ''} onclick={() => void add()}>{t('mqtt-subscribe')}</Button>
    </div>
    {#if error}<p class="err" role="alert" data-testid="mqtt-error">{error}</p>{/if}
  </Card>
</section>

<style>
  .subs {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    min-inline-size: 0;
  }
  h3 {
    margin: 0;
    font-size: var(--fs-note);
    font-weight: var(--fw-semibold);
  }
  ul {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
  }
  /* A long filter ends in `…`; the row's title holds it whole. */
  li {
    display: flex;
    gap: var(--s2);
    align-items: center;
    min-inline-size: 0;
    padding-block: var(--s1);
    list-style: none;
  }
  .filter {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mono {
    font-family: var(--mono);
    font-size: var(--fs-mono);
  }
  .qos {
    flex: none;
    color: var(--fg-2);
    font-size: var(--fs-small);
  }
  /* Field, QoS and Subscribe on one line that wraps when the aside is narrow. */
  .add {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s2);
    align-items: center;
    padding-block: var(--s1);
  }
  /* Not the kit's `.field`: that one stacks its children in a column and would squash the input's height. */
  .entry {
    display: flex;
    flex: 1 1 calc(var(--s5) * 5);
    min-inline-size: 0;
  }
  .entry > :global(input) {
    flex: 1;
    min-inline-size: 0;
  }
  .err {
    margin: 0;
    color: var(--err);
  }
</style>
