// Minimal dc runtime for static renders: {{ }} templates, sc-for, sc-if, helmet, DCLogic.renderVals and
// <dc-import name=X attr=...> (X.dc.html rendered inline with its data-props defaults overridden by the attributes).
// URL query: `k=v` overrides a prop of the page's component; `state.k=v` sets state `k` of every component after
// its constructor (page and imports), e.g. `Settings.dc.html?state.t=data` opens Settings on its Data section.
// `flush=1` is not a prop: it loads flush-sidebar.css (served next to this file) to render the sidebar flush.
class DCLogic { constructor(p) { this.props = p; this.state = {}; } setState(s) { Object.assign(this.state, s); } }
window.DCLogic = DCLogic;
const camel = (k) => k.replace(/-([a-z])/g, (_, c) => c.toUpperCase());
const ev = (expr, s) => { try { return new Function('s', 'with(s){return (' + expr + ')}')(s); } catch (e) { return undefined; } };
const sub = (str, s) => {
  const m = str.match(/^\s*\{\{([\s\S]+?)\}\}\s*$/);
  if (m) return ev(m[1], s);
  return str.replace(/\{\{([\s\S]+?)\}\}/g, (_, e) => { const v = ev(e, s); return v == null ? '' : String(v); });
};
const query = [...new URLSearchParams(location.search)].map(([k, v]) => [k, v === '1' ? true : v === '0' ? false : v]);
const stateOverride = Object.fromEntries(query.filter(([k]) => k.startsWith('state.')).map(([k, v]) => [k.slice(6), v]));
// Written while the head is parsed, so the stylesheet blocks the first render like mac.css does.
if (new URLSearchParams(location.search).get('flush') === '1') document.write('<link rel="stylesheet" href="./flush-sidebar.css">');
let pending = 0;
function done() { if (pending === 0) document.documentElement.setAttribute('data-ready', ''); }
function component(doc, extra) {
  const sc = doc.querySelector('script[type="text/x-dc"]');
  const defs = JSON.parse((sc && sc.dataset.props) || '{}');
  const props = {};
  for (const [k, v] of Object.entries(defs)) if (k[0] !== '$') props[k] = v.default;
  Object.assign(props, extra);
  const C = sc ? new Function('DCLogic', sc.textContent + '\nreturn Component;')(DCLogic) : class extends DCLogic { renderVals() { return {}; } };
  const comp = new C(props);
  Object.assign(comp.state, stateOverride);
  const host = doc.querySelector('x-dc');
  const helmet = host.querySelector('helmet');
  if (helmet) { for (const c of [...helmet.childNodes]) if (!(c.tagName === 'LINK' && document.head.querySelector(`link[href="${c.getAttribute('href')}"]`))) document.head.appendChild(document.importNode(c, true)); helmet.remove(); }
  const tpl = document.createElement('template');
  tpl.innerHTML = host.innerHTML;
  return { comp, tpl, host };
}
function walk(node, s, out) {
  for (const n of node.childNodes) {
    if (n.nodeType === 3) { out.appendChild(document.createTextNode(n.data.includes('{{') ? sub(n.data, s) : n.data)); continue; }
    if (n.nodeType !== 1) continue;
    const tag = n.tagName.toLowerCase();
    if (tag === 'sc-for') {
      const list = sub(n.getAttribute('list'), s) || [];
      const as = n.getAttribute('as');
      const idx = n.getAttribute('index') || n.getAttribute('index-as');
      [...list].forEach((it, i) => walk(n, Object.assign(Object.create(s), { [as]: it }, idx ? { [idx]: i } : {}), out));
      continue;
    }
    if (tag === 'sc-if') { if (sub(n.getAttribute('value'), s)) walk(n, s, out); continue; }
    if (tag === 'dc-import') {
      const props = {};
      for (const a of n.attributes) if (a.name !== 'name' && !a.name.startsWith('hint-')) props[camel(a.name)] = a.value.includes('{{') ? sub(a.value, s) : a.value;
      const box = document.createElement('div');
      box.style.display = 'contents';
      out.appendChild(box);
      pending++;
      fetch(`./${n.getAttribute('name')}.dc.html`).then((r) => r.text()).then((html) => {
        const doc = new DOMParser().parseFromString(html, 'text/html');
        const { comp, tpl } = component(doc, props);
        walk(tpl.content, Object.assign(Object.create(null), comp.renderVals()), box);
        pending--; done();
      });
      continue;
    }
    const el = document.createElementNS(n.namespaceURI, n.localName);
    for (const a of n.attributes) {
      const v = a.value.includes('{{') ? sub(a.value, s) : a.value;
      if (typeof v === 'function') continue;
      if (a.name === 'value' && tag === 'input') el.value = v ?? '';
      el.setAttribute(a.name, v == null ? '' : String(v));
    }
    walk(n.content || n, s, el);
    out.appendChild(el);
  }
}
document.addEventListener('DOMContentLoaded', () => {
  const extra = Object.fromEntries(query.filter(([k]) => !k.startsWith('state.') && k !== 'flush'));
  const { comp, tpl, host } = component(document, extra);
  const root = document.createElement('div');
  host.replaceWith(root);
  walk(tpl.content, Object.assign(Object.create(null), comp.renderVals()), root);
  done();
});
