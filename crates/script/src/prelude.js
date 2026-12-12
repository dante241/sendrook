// Defines the global `pm` from the job data; `native` records writes and tests and sends
// requests. Returns a function reading back the (possibly edited) request.
(function (native, data, expect) {
  "use strict";

  const editable = data.phase === "prerequest";
  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const lower = (s) => String(s).toLowerCase();

  function fail(message) {
    throw new expect.AssertionError(message);
  }

  // One variable scope: values set in this job win over the values it started with.
  function scope(name, initial) {
    const touched = new Map();
    const get = (key) => {
      key = String(key);
      if (touched.has(key)) return touched.get(key);
      return own(initial, key) ? initial[key] : undefined;
    };
    return {
      initial,
      touched,
      get,
      set(key, value) {
        key = String(key);
        value = String(value);
        touched.set(key, value);
        native.write(name, key, value);
      },
      unset(key) {
        key = String(key);
        touched.set(key, undefined);
        native.write(name, key, null);
      },
      has: (key) => get(key) !== undefined,
    };
  }

  const environment = scope("environment", data.vars.environment);
  const collection = scope("collection", data.vars.collection);
  const globals = scope("global", data.vars.global);
  const local = scope("local", data.vars.local);
  const api = (s) => ({ get: s.get, set: s.set, unset: s.unset, has: s.has });
  const row = data.vars.data;
  const iterationData = {
    get: (key) => (own(row, String(key)) ? row[String(key)] : undefined),
    has: (key) => own(row, String(key)),
    toObject: () => Object.assign({}, row),
  };

  // The winning value: local first, then the data row, then a value a script set in a scope
  // (environment over collection over global, a lower scope only when it gave the starting
  // value), else the value resolved before the job. Once the scope that gave the value is
  // unset, the lower scopes' current values decide.
  function resolve(key) {
    key = String(key);
    if (local.has(key)) return local.get(key);
    if (own(row, key)) return row[key];
    const resolved = own(data.vars.resolved, key) ? data.vars.resolved[key] : undefined;
    let unset = false;
    for (const s of [environment, collection, globals]) {
      if (unset) {
        const value = s.get(key);
        if (value !== undefined) return value;
        continue;
      }
      if (!s.touched.has(key)) continue;
      const startedHere = resolved === undefined || resolved === s.initial[key];
      const value = s.touched.get(key);
      if (value === undefined) unset = startedHere;
      else if (s === environment || startedHere) return value;
    }
    return unset ? undefined : resolved;
  }

  const req = {
    url: data.request.url,
    method: data.request.method,
    body: data.request.body == null ? null : data.request.body,
    headers: data.request.headers.map((h, index) => ({
      key: h.key,
      value: h.value,
      enabled: h.enabled,
      index,
    })),
  };
  const findHeader = (name) => req.headers.find((h) => h.enabled && lower(h.key) === lower(name));
  const addHeader = (h) => {
    if (editable) req.headers.push({ key: String(h.key), value: String(h.value), enabled: true, index: -1 });
  };

  function url() {
    const u = new String(req.url);
    u.update = (value) => {
      if (editable) req.url = String(value);
    };
    return u;
  }

  const request = {
    get url() {
      return url();
    },
    set url(value) {
      if (editable) req.url = String(value);
    },
    get method() {
      return req.method;
    },
    set method(value) {
      if (editable) req.method = String(value);
    },
    headers: {
      add: addHeader,
      upsert(h) {
        const found = findHeader(h.key);
        if (!found) addHeader(h);
        else if (editable) found.value = String(h.value);
      },
      remove(name) {
        if (editable) req.headers = req.headers.filter((h) => lower(h.key) !== lower(name));
      },
      get(name) {
        const h = findHeader(name);
        return h ? h.value : undefined;
      },
    },
    body: {
      get raw() {
        return req.body === null ? undefined : req.body;
      },
      set raw(value) {
        if (editable) req.body = String(value);
      },
    },
  };

  function response(r) {
    const header = (name) => {
      const h = r.headers.find((pair) => lower(pair[0]) === lower(name));
      return h ? h[1] : undefined;
    };
    return {
      code: r.code,
      status: r.status,
      responseTime: r.responseTime,
      headers: { get: header },
      text: () => r.body,
      json: () => JSON.parse(r.body),
      to: {
        have: {
          status(code) {
            if (r.code !== code) fail("expected response to have status code " + code + " but got " + r.code);
            return true;
          },
          header(name) {
            if (header(name) === undefined) fail("expected response to have header '" + name + "'");
            return true;
          },
        },
        be: {
          get ok() {
            if (r.code < 200 || r.code > 299) fail("expected response code to be 2XX but got " + r.code);
            return true;
          },
        },
      },
    };
  }

  function test(name, fn) {
    const started = native.now();
    let error = null;
    try {
      fn();
    } catch (e) {
      error = (e && e.message) || String(e);
    }
    native.test(String(name), error === null, error, native.now() - started);
  }

  function sendRequest(target, callback) {
    const spec = typeof target === "object" && target !== null ? target : { url: target };
    const target_url = spec.url !== null && typeof spec.url === "object" && own(spec.url, "raw") ? spec.url.raw : spec.url;
    const given = spec.header || spec.headers || [];
    const headers = Array.isArray(given)
      ? given.map((h) => [String(h.key), String(h.value)])
      : Object.keys(given).map((k) => [k, String(given[k])]);
    const body = spec.body && spec.body.mode === "raw" && spec.body.raw != null ? String(spec.body.raw) : null;
    const method = spec.method ? String(spec.method) : "GET";
    const reply = native.send(String(target_url), method, headers, body);
    if (typeof callback !== "function") return;
    if (reply.error) callback(reply.error, null);
    else callback(null, response(reply.response));
  }

  const pm = {
    environment: api(environment),
    collectionVariables: api(collection),
    globals: api(globals),
    variables: {
      get: resolve,
      set: local.set,
      has: (key) => resolve(key) !== undefined,
    },
    iterationData,
    request,
    info: {
      eventName: data.phase,
      requestName: data.info.requestName,
      requestId: data.info.requestId,
      iteration: data.info.iteration,
      iterationCount: data.info.iterationCount,
    },
    test,
    expect,
    sendRequest,
  };
  if (data.response) pm.response = response(data.response);
  globalThis.pm = pm;

  return () => ({ url: req.url, method: req.method, body: req.body, headers: req.headers });
})
