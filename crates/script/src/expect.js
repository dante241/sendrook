// `pm.expect`: the chai subset Postman scripts use, with chai-style failure messages.
(function () {
  "use strict";

  class AssertionError extends Error {
    constructor(message) {
      super(message);
      this.name = "AssertionError";
    }
  }

  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);

  // How chai prints a value in a message: `[ 1, 2 ]`, `'x'`, `{ a: 1 }`, bare numbers.
  function inspect(v, depth) {
    depth = depth || 0;
    if (v === null) return "null";
    if (v === undefined) return "undefined";
    if (typeof v === "string") return "'" + v + "'";
    if (typeof v === "symbol") return v.toString();
    if (typeof v === "function") return v.name ? "[Function " + v.name + "]" : "[Function]";
    if (typeof v !== "object") return String(v);
    if (v instanceof RegExp) return String(v);
    if (v instanceof Date) return v.toISOString();
    if (Array.isArray(v)) {
      if (v.length === 0) return "[]";
      if (depth > 2) return "[Array]";
      return "[ " + v.map((x) => inspect(x, depth + 1)).join(", ") + " ]";
    }
    const keys = Object.keys(v);
    if (keys.length === 0) return "{}";
    if (depth > 2) return "[Object]";
    return "{ " + keys.map((k) => k + ": " + inspect(v[k], depth + 1)).join(", ") + " }";
  }

  function deepEqual(a, b) {
    if (Object.is(a, b)) return true;
    if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
    if (Object.getPrototypeOf(a) !== Object.getPrototypeOf(b)) return false;
    if (a instanceof Date) return a.getTime() === b.getTime();
    if (a instanceof RegExp) return String(a) === String(b);
    const ka = Object.keys(a);
    const kb = Object.keys(b);
    return ka.length === kb.length && ka.every((k) => own(b, k) && deepEqual(a[k], b[k]));
  }

  function typeOf(v) {
    if (v === null) return "null";
    if (Array.isArray(v)) return "array";
    if (v instanceof RegExp) return "regexp";
    if (v instanceof Date) return "date";
    return typeof v;
  }

  function sizeOf(v) {
    if (v instanceof Map || v instanceof Set) return v.size;
    return v === null || v === undefined ? undefined : v.length;
  }

  class Assertion {
    constructor(value) {
      this._value = value;
      this._negate = false;
    }

    _assert(ok, phrase) {
      if (Boolean(ok) === this._negate) {
        const not = this._negate ? "not " : "";
        throw new AssertionError("expected " + inspect(this._value) + " to " + not + phrase);
      }
      return this;
    }

    get not() {
      this._negate = !this._negate;
      return this;
    }

    equal(b) {
      return this._assert(this._value === b, "equal " + inspect(b));
    }

    eql(b) {
      return this._assert(deepEqual(this._value, b), "deeply equal " + inspect(b));
    }

    a(type) {
      const t = String(type).toLowerCase();
      const article = /^[aeiou]/.test(t) ? "an" : "a";
      return this._assert(typeOf(this._value) === t, "be " + article + " " + t);
    }

    include(b) {
      const v = this._value;
      let ok = false;
      if (typeof v === "string") ok = v.includes(String(b));
      else if (Array.isArray(v)) ok = v.some((x) => x === b);
      else if (v instanceof Set) ok = v.has(b);
      else if (v !== null && typeof v === "object" && b !== null && typeof b === "object") {
        ok = Object.keys(b).every((k) => own(v, k) && deepEqual(v[k], b[k]));
      }
      return this._assert(ok, "include " + inspect(b));
    }

    property(name, ...value) {
      const v = this._value;
      const has = v !== null && v !== undefined && name in Object(v);
      if (value.length === 0) return this._assert(has, "have property '" + name + "'");
      return this._assert(
        has && v[name] === value[0],
        "have property '" + name + "' of " + inspect(value[0]),
      );
    }

    above(n) {
      return this._assert(this._value > n, "be above " + inspect(n));
    }

    below(n) {
      return this._assert(this._value < n, "be below " + inspect(n));
    }

    least(n) {
      return this._assert(this._value >= n, "be at least " + inspect(n));
    }

    most(n) {
      return this._assert(this._value <= n, "be at most " + inspect(n));
    }

    lengthOf(n) {
      return this._assert(sizeOf(this._value) === n, "have a length of " + inspect(n));
    }

    match(re) {
      return this._assert(String(this._value).search(re) !== -1, "match " + String(re));
    }

    oneOf(list) {
      return this._assert(list.includes(this._value), "be one of " + inspect(list));
    }

    get ok() {
      return this._assert(this._value, "be truthy");
    }

    get true() {
      return this._assert(this._value === true, "be true");
    }

    get false() {
      return this._assert(this._value === false, "be false");
    }

    get null() {
      return this._assert(this._value === null, "be null");
    }

    get undefined() {
      return this._assert(this._value === undefined, "be undefined");
    }

    get empty() {
      const v = this._value;
      let empty = false;
      if (typeof v === "string" || Array.isArray(v)) empty = v.length === 0;
      else if (v instanceof Map || v instanceof Set) empty = v.size === 0;
      else if (v !== null && typeof v === "object") empty = Object.keys(v).length === 0;
      return this._assert(empty, "be empty");
    }

    get exist() {
      return this._assert(this._value !== null && this._value !== undefined, "exist");
    }
  }

  const proto = Assertion.prototype;
  for (const word of ["to", "be", "been", "is", "that", "which", "and", "has", "have", "with", "at", "of", "same"]) {
    Object.defineProperty(proto, word, {
      get() {
        return this;
      },
    });
  }
  const aliases = {
    eq: "equal",
    equals: "equal",
    an: "a",
    contain: "include",
    includes: "include",
    contains: "include",
    gt: "above",
    lt: "below",
    gte: "least",
    lte: "most",
  };
  for (const alias of Object.keys(aliases)) proto[alias] = proto[aliases[alias]];

  function expect(value) {
    return new Assertion(value);
  }
  expect.AssertionError = AssertionError;
  return expect;
})
