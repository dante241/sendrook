// Colour values of the token sheet: parsing CSS colours and WCAG 2.x contrast.

/** sRGB channels and alpha, each in [0, 1]. */
export interface Color {
  r: number;
  g: number;
  b: number;
  a: number;
}

/**
 * Tokens drawn as decoration only (the border of a button that carries a text label, dividers), so they
 * are not held to the 3:1 non-text minimum. Closed list: an input or checkbox border is never on it.
 */
export const NON_TEXT_EXEMPT: readonly string[] = ['--ctl-border', '--sep', '--sep-strong', '--sep-soft'];

/** Splits a comma-separated list at the top level (commas inside parentheses stay). */
function splitTopLevel(list: string): string[] {
  const parts: string[] = [];
  let depth = 0;
  let current = '';
  for (const ch of list) {
    if (ch === '(') depth++;
    if (ch === ')') depth--;
    if (ch === ',' && depth === 0) {
      parts.push(current.trim());
      current = '';
    } else current += ch;
  }
  parts.push(current.trim());
  return parts;
}

const channel = (raw: string, scale: number) => (raw.endsWith('%') ? parseFloat(raw) / 100 : parseFloat(raw) / scale);

/** Colour of `color-mix(in srgb, A [p%], B [q%])` arguments, premultiplied like browsers compute it. */
function mix(args: string): Color | null {
  const stops = splitTopLevel(args).map((arg) => {
    const m = /^(.*?)\s+(\d*\.?\d+)%$/.exec(arg);
    return { color: parseColor(m ? m[1] : arg), pct: m ? Number(m[2]) : null };
  });
  if (stops.length !== 2) return null;
  const [first, second] = stops;
  if (!first.color || !second.color) return null;
  let p1 = first.pct;
  let p2 = second.pct;
  if (p1 === null && p2 === null) [p1, p2] = [50, 50];
  else if (p1 === null) p1 = 100 - (p2 as number);
  else if (p2 === null) p2 = 100 - p1;
  const sum = (p1 as number) + (p2 as number);
  if (sum <= 0) return null;
  const w1 = (p1 as number) / sum;
  const w2 = (p2 as number) / sum;
  const c1 = first.color;
  const c2 = second.color;
  const alpha = c1.a * w1 + c2.a * w2;
  const premultiplied = (k: 'r' | 'g' | 'b') => (alpha === 0 ? 0 : (c1[k] * c1.a * w1 + c2[k] * c2.a * w2) / alpha);
  return { r: premultiplied('r'), g: premultiplied('g'), b: premultiplied('b'), a: alpha * Math.min(1, sum / 100) };
}

/**
 * Colour of a CSS value: `#rgb`, `#rrggbb(aa)`, `rgb()`/`rgba()` (comma or space syntax), `transparent`,
 * `white`, `black` and `color-mix(in srgb, …)` of those; `null` for anything else (including `var()`).
 */
export function parseColor(value: string): Color | null {
  const v = value.trim().toLowerCase();
  if (v === 'transparent') return { r: 0, g: 0, b: 0, a: 0 };
  if (v === 'white') return { r: 1, g: 1, b: 1, a: 1 };
  if (v === 'black') return { r: 0, g: 0, b: 0, a: 1 };
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/.exec(v);
  if (hex) {
    const h = hex[1].length === 3 ? [...hex[1]].map((c) => c + c).join('') : hex[1];
    const at = (i: number) => parseInt(h.slice(i, i + 2), 16) / 255;
    return { r: at(0), g: at(2), b: at(4), a: h.length === 8 ? at(6) : 1 };
  }
  const rgb = /^rgba?\(([^()]*)\)$/.exec(v);
  if (rgb) {
    const parts = rgb[1].split(/[\s,/]+/).filter(Boolean);
    if (parts.length < 3 || parts.length > 4) return null;
    const [r, g, b] = parts.slice(0, 3).map((p) => channel(p, 255));
    const a = parts[3] === undefined ? 1 : channel(parts[3], 1);
    return [r, g, b, a].some(Number.isNaN) ? null : { r, g, b, a };
  }
  const colorMix = /^color-mix\(\s*in\s+srgb\s*,(.*)\)$/s.exec(v);
  return colorMix ? mix(colorMix[1]) : null;
}

const toLinear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);

/** WCAG 2.x relative luminance (alpha ignored). */
export function luminance(c: Color): number {
  return 0.2126 * toLinear(c.r) + 0.7152 * toLinear(c.g) + 0.0722 * toLinear(c.b);
}

/** WCAG 2.x contrast ratio of two opaque colours. */
export function contrastRatio(a: Color, b: Color): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}
