// The main window on `CurrencyConverter` (SOAP): the sidebar with Demo and Protocols, `CurrencyConverter`
// the one open request on `ConvertCurrency` (10 USD to EUR in the Envelope tab), its WSDL loaded in the
// Operations aside (`CurrencyConverter` › `CurrencyConverterSoap` (SOAP 1.1) › `ConvertCurrency` picked,
// `ListCurrencies`, then `CurrencyConverterSoap12` (SOAP 1.2)), sent, with the endpoint's 200 envelope
// holding `ConvertCurrencyResult` 9.2.
import { tick } from 'svelte';
import App from '../../App.svelte';
import { protocolWindow } from '../fixture-data';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'request-pane',
  async setup(ctx) {
    const { soap } = ctx.data.protocols;
    protocolWindow(ctx.data, ctx.data.ids.soap);
    ctx.data.response = soap.response;
    ctx.data.responseBody = soap.body;
    ctx.mockIpc({});
    ctx.mount(App, {});
    if (await shown('[data-testid="soap-editor"]')) {
      (await shown('[data-testid="soap-wsdl-load"]'))?.click();
      await shown('[data-testid="soap-operation"]');
      (await shown('[data-testid="soap-send"]:not(:disabled)'))?.click();
      await shown('[data-testid="resp-tab-body"]');
    }
    (document.activeElement as HTMLElement | null)?.blur();
    await tick();
  },
} satisfies FixtureScreenModule;
