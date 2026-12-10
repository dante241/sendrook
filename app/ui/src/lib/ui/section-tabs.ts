/**
 * The tabs a row of section tabs shows when it has `room` px for them: every tab when they all fit;
 * otherwise the leading tabs that fit beside the More button (`more`: its width plus the gap before
 * it), and the active tab, which always shows. `widths` are the tabs' full widths, `gap` the space
 * between two tabs. Indices in tab order.
 */
export function fitTabs(widths: readonly number[], gap: number, room: number, more: number, active: number): number[] {
  const span = (ids: readonly number[]) => ids.reduce((sum, i) => sum + widths[i], 0) + gap * Math.max(0, ids.length - 1);
  const all = widths.map((_, i) => i);
  if (span(all) <= room) return all;
  const keep = active >= 0 && active < widths.length ? [active] : [];
  const shown: number[] = [];
  for (const i of all) {
    if (i === active) continue;
    if (span([...shown, i, ...keep]) > room - more) break;
    shown.push(i);
  }
  return [...shown, ...keep].sort((a, b) => a - b);
}
