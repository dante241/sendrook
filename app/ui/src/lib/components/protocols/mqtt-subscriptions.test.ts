// The Subscriptions card's topic filter field.

import { cleanup, render } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import MqttSubscriptions from './MqttSubscriptions.svelte';

afterEach(cleanup);

describe('MqttSubscriptions', () => {
  it('the topic filter is a kit input outside the column-stacking kit `.field` wrapper', () => {
    const { getByTestId } = render(MqttSubscriptions, { props: { tabId: 't1', subscriptions: [], live: false, onchange: () => {} } });
    const input = getByTestId('mqtt-filter-input');
    expect(input.classList.contains('input')).toBe(true);
    // The kit's `.field` lays its children out in a column, which squashes a flex-grown input's height.
    expect(input.parentElement?.closest('.field')).toBeNull();
  });
});
