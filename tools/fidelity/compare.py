#!/usr/bin/env python3
"""Mockup fidelity gate for the fixture screens.

Compares each app capture `<evidence>/app/<id>.png` with the window of its design artboard
(`docs/design/sendrook-ui/screens/<Artboard>.png`) listed in `tools/fidelity/screens.json`, on the
part of the window that no mask covers. A pair passes when at least 98 % of those pixels are within
16/255 on every channel and the mean grey SSIM over 16 px blocks is at least 0.95.

A pair with `regions` (D64) scores each app box against a ref box of the same size, with the masks moved
along; pixels outside every region must be listed in `exempt`. The union of the regions decides the pair;
a region under the thresholds on its own is reported as a WARN with its `cause`.

Usage (dev only; Python 3 + Pillow + numpy):
  python3 tools/fidelity/compare.py                 # score every pair, write diffs + REPORT.md, exit 1 on any FAIL
  python3 tools/fidelity/compare.py --screens main,palette   # gate only these fixture screens
  python3 tools/fidelity/compare.py --report-only   # write diffs + REPORT.md, always exit 0
  python3 tools/fidelity/compare.py --frame main-light       # capture viewport of a pair, `WxH`
  python3 tools/fidelity/compare.py --hash          # current source hash (app/ui/src + locales)
  python3 tools/fidelity/compare.py --self-test     # check the metrics, masks and stale detection
  python3 tools/fidelity/compare.py --evidence DIR  # read captures from DIR/app, write DIR/diff + DIR/REPORT.md

Captures come from `tools/fidelity/capture.js`; each has a sidecar `<id>.json` whose `src_hash` must
equal the current source hash, otherwise the pair fails as a stale capture.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
import tempfile
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SCREENS = Path(__file__).with_name('screens.json')
DEFAULT_EVIDENCE = ROOT / 'agents/planning/sendrook/phases/M4R-ui-redesign/evidence/fidelity'
HASH_PATHS = ('app/ui/src', 'locales')

PIXEL_TOLERANCE = 16
PIXEL_MIN = 98.0
SSIM_MIN = 0.95
BLOCK = 16
BLOCK_MASKED_MAX = 0.5
MENU_BAR = 26


def load_rgb(path: Path) -> np.ndarray:
    with Image.open(path) as im:
        return np.asarray(im.convert('RGB'))


# ---------------------------------------------------------------- window frame on an artboard


def desk_pixels(a: np.ndarray) -> np.ndarray:
    """Pixels of the blue-grey desk wallpaper (light and dark) around a mockup window."""
    a = a.astype(np.int16)
    r, g, b = a[..., 0], a[..., 1], a[..., 2]
    # A blue cast of 5, not 6: the last row of the dark window shadow lands on either depending on the renderer.
    return (b - r >= 5) & (b >= g) & (a.max(-1) < 150)


def longest_run(flags: np.ndarray, gap: int) -> tuple[int, int]:
    """First and last index of the longest run of True, bridging holes of up to `gap` False."""
    idx = np.flatnonzero(flags)
    if idx.size == 0:
        return 0, -1
    breaks = np.flatnonzero(np.diff(idx) > gap + 1)
    starts = np.concatenate(([idx[0]], idx[breaks + 1]))
    ends = np.concatenate((idx[breaks], [idx[-1]]))
    best = int(np.argmax(ends - starts))
    return int(starts[best]), int(ends[best])


def find_frame(a: np.ndarray) -> tuple[int, int, int, int]:
    """(x, y, w, h) of the window on an artboard; the whole image when there is no desk around it."""
    h, w = a.shape[:2]
    desk = desk_pixels(a)
    if desk[:, 0].mean() < 0.5:
        return 0, 0, w, h
    window = ~desk
    window[:MENU_BAR] = False
    y0, y1 = MENU_BAR, h - 1
    # Rows bridge thin bluish bands inside the window (a focused URL field); columns stop at the
    # desk strip left of a page scrollbar.
    for share in (0.2, 0.5):
        x0, x1 = longest_run(window[y0:y1 + 1].mean(0) > share, 4)
        y0, y1 = longest_run(window[:, x0:x1 + 1].mean(1) > share, 16)
    return x0, y0, x1 - x0 + 1, y1 - y0 + 1


@lru_cache(maxsize=None)
def artboard_window(path: str) -> tuple[np.ndarray, tuple[int, int, int, int]]:
    a = load_rgb(ROOT / path)
    x, y, w, h = find_frame(a)
    return a[y:y + h, x:x + w], (x, y, w, h)


# ---------------------------------------------------------------- scoring


def mask_array(w: int, h: int, masks: list[dict]) -> np.ndarray:
    covered = np.zeros((h, w), bool)
    for m in masks:
        covered[max(m['y'], 0):max(m['y'] + m['h'], 0), max(m['x'], 0):max(m['x'] + m['w'], 0)] = True
    return covered


def grey(a: np.ndarray) -> np.ndarray:
    return a[..., :3].astype(np.float64) @ np.array([0.299, 0.587, 0.114])


def block_scores(ref: np.ndarray, app: np.ndarray, covered: np.ndarray) -> np.ndarray:
    """SSIM of each 16 px block of grey over its unmasked pixels; blocks over half masked are left out."""
    h, w = covered.shape
    ph, pw = -h % BLOCK, -w % BLOCK
    pad = ((0, ph), (0, pw))
    real = np.pad(np.ones((h, w), bool), pad)
    valid = np.pad(~covered, pad)

    def blocks(x: np.ndarray) -> np.ndarray:
        nby, nbx = x.shape[0] // BLOCK, x.shape[1] // BLOCK
        return x.reshape(nby, BLOCK, nbx, BLOCK).swapaxes(1, 2).reshape(nby * nbx, BLOCK * BLOCK)

    gx, gy = blocks(np.pad(grey(ref), pad)), blocks(np.pad(grey(app), pad))
    v, r = blocks(valid).astype(np.float64), blocks(real).sum(1)
    n = v.sum(1)
    keep = (n >= 2) & (r - n <= BLOCK_MASKED_MAX * r)
    if not keep.any():
        return np.zeros(0)
    gx, gy, v, n = gx[keep], gy[keep], v[keep], n[keep]
    mx, my = (gx * v).sum(1) / n, (gy * v).sum(1) / n
    dx, dy = gx - mx[:, None], gy - my[:, None]
    vx, vy = (dx * dx * v).sum(1) / n, (dy * dy * v).sum(1) / n
    cov = (dx * dy * v).sum(1) / n
    c1, c2 = (0.01 * 255) ** 2, (0.03 * 255) ** 2
    s = ((2 * mx * my + c1) * (2 * cov + c2)) / ((mx * mx + my * my + c1) * (vx + vy + c2))
    return s


def block_ssim(ref: np.ndarray, app: np.ndarray, covered: np.ndarray) -> float:
    """Mean block SSIM (`block_scores`); 1.0 when every block is masked."""
    s = block_scores(ref, app, covered)
    return float(s.mean()) if s.size else 1.0


def score(ref: np.ndarray, app: np.ndarray, covered: np.ndarray) -> tuple[float, float, np.ndarray]:
    """(pixel %, block SSIM, per-pixel max channel difference) on the unmasked pixels."""
    diff = np.abs(ref.astype(np.int16) - app.astype(np.int16)).max(-1)
    open_px = ~covered
    total = int(open_px.sum())
    pixel = 100.0 if total == 0 else 100.0 * int(((diff <= PIXEL_TOLERANCE) & open_px).sum()) / total
    return pixel, block_ssim(ref, app, covered), diff


def heatmap(app: np.ndarray, diff: np.ndarray, covered: np.ndarray) -> Image.Image:
    """App capture faded to grey, deviations over the tolerance from yellow to red, masks hatched."""
    out = (0.35 * grey(app) + 0.65 * 255)[..., None].repeat(3, -1)
    t = np.clip((diff.astype(np.float64) - PIXEL_TOLERANCE) / 112.0, 0, 1)[..., None]
    hot = np.concatenate([np.full_like(t, 255.0), 220.0 * (1 - t), np.zeros_like(t)], -1)
    over = (diff > PIXEL_TOLERANCE)[..., None]
    out = np.where(over, 0.15 * out + 0.85 * hot, out)
    h, w = covered.shape
    yy, xx = np.mgrid[0:h, 0:w]
    stripe = (((xx + yy) // 6) % 2 == 0)[..., None]
    hatch = np.where(stripe, np.array([200.0, 60.0, 200.0]), np.array([235.0, 235.0, 235.0]))
    out = np.where(covered[..., None], 0.5 * out + 0.5 * hatch, out)
    return Image.fromarray(out.round().astype(np.uint8))


# ---------------------------------------------------------------- captures


def src_hash(root: Path = ROOT) -> str:
    """sha256 over path + content of every tracked or untracked (not ignored) file under HASH_PATHS."""
    listed = subprocess.run(
        ['git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard', '--', *HASH_PATHS],
        cwd=root, capture_output=True, check=True,
    ).stdout.decode()
    digest = hashlib.sha256()
    for rel in sorted({p for p in listed.split('\0') if p}):
        f = root / rel
        if f.is_file():
            digest.update(rel.encode() + b'\0' + f.read_bytes() + b'\0')
    return digest.hexdigest()


def crop_box(pair: dict, w: int, h: int) -> tuple[int, int, int, int]:
    c = pair.get('crop') or {'x': 0, 'y': 0, 'w': w, 'h': h}
    return c['x'], c['y'], c['w'], c['h']


def box_area(w: int, h: int, boxes: list[list[int]]) -> np.ndarray:
    return mask_array(w, h, [{'x': x, 'y': y, 'w': bw, 'h': bh} for x, y, bw, bh in boxes])


def region_errors(pair: dict, w: int, h: int) -> list[str]:
    """Schema problems of a pair's regions: same-size app and ref boxes inside the window, no crop."""
    errors = ['crop and regions are exclusive'] if 'crop' in pair else []
    for r in pair['regions']:
        (ax, ay, aw, ah), (rx, ry, rw, rh) = r['app'], r['ref']
        if (aw, ah) != (rw, rh) or aw <= 0 or ah <= 0:
            errors.append(f"region {r['name']}: app box {aw}x{ah}, ref box {rw}x{rh}")
        elif min(ax, ay, rx, ry) < 0 or max(ax, rx) + aw > w or max(ay, ry) + ah > h:
            errors.append(f"region {r['name']} outside the {w}x{h} window")
    return errors


def region_gaps(pair: dict, w: int, h: int) -> list[str]:
    """Window pixels, on the app or the ref side, that neither a region nor an `exempt` entry covers."""
    gaps = []
    for side in ('app', 'ref'):
        boxes = [r[side] for r in pair['regions']] + [b for e in pair.get('exempt', []) for b in e.get(side, [])]
        gap = int((~box_area(w, h, boxes)).sum())
        if gap:
            gaps.append(f'{side}: {gap} px outside every region and not exempt')
    return gaps


def region_masks(masks: list[dict], region: dict) -> np.ndarray:
    """Masks (artboard-window coordinates) that apply to `region`, moved into its ref box."""
    rx, ry, rw, rh = region['ref']
    moved = [dict(m, x=m['x'] - rx, y=m['y'] - ry) for m in masks if region['name'] in m.get('regions', [region['name']])]
    return mask_array(rw, rh, moved)


def score_regions(pair: dict, ref: np.ndarray, app: np.ndarray) -> tuple[list[dict], float, float, np.ndarray, np.ndarray]:
    """Scores each region (app box against ref box, its masks applied) and their union; returns the per-region
    rows, union pixel % and block SSIM, and the difference and not-compared maps in app coordinates."""
    h, w = app.shape[:2]
    diff_map, covered_map = np.zeros((h, w), np.int16), np.ones((h, w), bool)
    ok_all = open_all = 0
    blocks, rows = [], []
    for r in pair['regions']:
        (ax, ay, rw, rh), (bx, by, _, _) = r['app'], r['ref']
        covered = region_masks(pair['masks'], r)
        a, b = app[ay:ay + rh, ax:ax + rw], ref[by:by + rh, bx:bx + rw]
        diff = np.abs(b.astype(np.int16) - a.astype(np.int16)).max(-1)
        open_px = ~covered
        n, ok = int(open_px.sum()), int(((diff <= PIXEL_TOLERANCE) & open_px).sum())
        s = block_scores(b, a, covered)
        ok_all, open_all = ok_all + ok, open_all + n
        blocks.append(s)
        pixel, ssim = (100.0 * ok / n if n else 100.0), (float(s.mean()) if s.size else 1.0)
        rows.append({'name': r['name'], 'app': r['app'], 'ref': r['ref'], 'reason': r['reason'], 'pixel': pixel,
                     'ssim': ssim, 'warn': pixel < PIXEL_MIN or ssim < SSIM_MIN, 'cause': r.get('cause', '')})
        box = (slice(ay, ay + rh), slice(ax, ax + rw))
        diff_map[box] = np.where(open_px, np.maximum(diff_map[box], diff), diff_map[box])
        covered_map[box] &= covered
    union = np.concatenate(blocks) if blocks else np.zeros(0)
    pixel = 100.0 * ok_all / open_all if open_all else 100.0
    return rows, pixel, (float(union.mean()) if union.size else 1.0), diff_map, covered_map


def evaluate(pair: dict, current_hash: str, evidence: Path) -> dict:
    """Scores one pair and writes its heatmap; `status` is PASS or FAIL with `reason`. A pair with `regions` is
    gated on the union of its aligned regions; a region under the thresholds is reported as a WARN only."""
    ref, (_, _, w, h) = artboard_window(pair['artboard'])
    row = {'id': pair['id'], 'artboard': Path(pair['artboard']).stem, 'pixel': None, 'ssim': None,
           'status': 'FAIL', 'reason': '', 'masks': pair['masks'], 'regions': None, 'exempt': pair.get('exempt', []),
           'warns': []}
    shot, sidecar = evidence / 'app' / f"{pair['id']}.png", evidence / 'app' / f"{pair['id']}.json"
    if not shot.is_file() or not sidecar.is_file():
        row['reason'] = 'missing capture'
        return row
    app = load_rgb(shot)
    if app.shape[:2] != (h, w):
        row['reason'] = f'capture is {app.shape[1]}x{app.shape[0]}, window is {w}x{h}'
        return row
    gaps = []
    if 'regions' in pair:
        errors = region_errors(pair, w, h)
        if errors:
            row['reason'] = '; '.join(errors)
            return row
        gaps = region_gaps(pair, w, h)
        row['regions'], pixel, ssim, diff, covered = score_regions(pair, ref, app)
        shown = app
    else:
        x, y, cw, ch = crop_box(pair, w, h)
        covered = mask_array(w, h, pair['masks'])[y:y + ch, x:x + cw]
        ref, shown = ref[y:y + ch, x:x + cw], app[y:y + ch, x:x + cw]
        pixel, ssim, diff = score(ref, shown, covered)
    row['pixel'], row['ssim'] = pixel, ssim
    (evidence / 'diff').mkdir(parents=True, exist_ok=True)
    heatmap(shown, diff, covered).quantize(colors=64).save(evidence / 'diff' / f"{pair['id']}.png", optimize=True)
    row['warns'] = [r for r in row['regions'] or [] if r['warn']]
    if json.loads(sidecar.read_text()).get('src_hash') != current_hash:
        row['reason'] = 'stale capture'
    elif gaps:
        row['reason'] = '; '.join(gaps)
    elif pixel < PIXEL_MIN or ssim < SSIM_MIN:
        row['reason'] = 'below threshold'
    else:
        row['status'] = 'PASS'
    return row


# ---------------------------------------------------------------- report


def mask_summary(masks: list[dict]) -> str:
    native = sum(1 for m in masks if m['phase'] == 'native')
    parts = [f'native window chrome ×{native}'] if native else []
    seen = []
    for m in masks:
        label = f"{m['reason']} ({m['phase']})"
        if m['phase'] != 'native' and label not in seen:
            seen.append(label)
    return '; '.join(parts + seen) or '—'


def fmt_box(b: list[int]) -> str:
    return ','.join(map(str, b))


def write_report(rows: list[dict], current_hash: str, path: Path) -> None:
    passed = sum(r['status'] == 'PASS' for r in rows)
    out = [
        '# Mockup fidelity',
        '',
        'Written by `python3 tools/fidelity/compare.py`; captures by `tools/fidelity/capture.js`.',
        f'Gate per pair: ≥ {PIXEL_MIN:g} % of unmasked window pixels within {PIXEL_TOLERANCE}/255 on every '
        f'channel and mean grey SSIM over {BLOCK} px blocks ≥ {SSIM_MIN}. Masks list reason and phase; '
        'heatmaps in `diff/` hatch masked areas. A pair with regions (D64) is gated on the union of its aligned '
        'regions (app box against ref box); its row shows the union. A region under the same thresholds is a WARN, '
        'listed with its cause below the table, not a failure.',
        f'Source hash `{current_hash[:16]}` (app/ui/src + locales).',
        '',
        f'**{passed} / {len(rows)} pairs pass.**',
        '',
        '| id | artboard | pixel % | SSIM | result | images | masked areas |',
        '|---|---|---|---|---|---|---|',
    ]
    for r in rows:
        pixel = '—' if r['pixel'] is None else f"{r['pixel']:.2f}"
        ssim = '—' if r['ssim'] is None else f"{r['ssim']:.3f}"
        result = r['status'] + (f" ({r['reason']})" if r['reason'] and r['reason'] != 'below threshold' else '')
        if r['warns']:
            result += f" · {len(r['warns'])} WARN"
        images = f"[app](app/{r['id']}.png) · [diff](diff/{r['id']}.png)" if r['pixel'] is not None else '—'
        out.append(f"| {r['id']} | {r['artboard']} | {pixel} | {ssim} | {result} | {images} | {mask_summary(r['masks'])} |")
    warns = [(r, g) for r in rows for g in r['warns']]
    if warns:
        out += ['', '## WARN regions', '', 'Regions under the per-pair thresholds; their pair passes or fails on the union.',
                '', '| pair | region | pixel % | SSIM | cause |', '|---|---|---|---|---|']
        out += [f"| {r['id']} | {g['name']} | {g['pixel']:.2f} | {g['ssim']:.3f} | {g['cause'] or '—'} |" for r, g in warns]
    regional = [r for r in rows if r['regions']]
    if regional:
        out += ['', '## Regions (D64)', '',
                'Boxes are `x,y,w,h` in window pixels; outside every region only the exempt areas listed are left out.']
    for r in regional:
        out += ['', f"### {r['id']}", '', '| region | app box | ref box | pixel % | SSIM | result | why a region |',
                '|---|---|---|---|---|---|---|']
        for g in r['regions']:
            out.append(f"| {g['name']} | {fmt_box(g['app'])} | {fmt_box(g['ref'])} | {g['pixel']:.2f} | {g['ssim']:.3f} | "
                       f"{'WARN' if g['warn'] else 'PASS'} | {g['reason']} |")
        for e in r['exempt']:
            boxes = '; '.join(f"{side} {' + '.join(map(fmt_box, e[side]))}" for side in ('app', 'ref') if e.get(side))
            out.append(f"\nExempt — {e['name']} ({boxes}): {e['reason']}")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text('\n'.join(out) + '\n')


# ---------------------------------------------------------------- self-test


def self_test() -> int:
    failures = []

    def check(name: str, ok: bool, detail: str = '') -> None:
        print(f"{'ok  ' if ok else 'FAIL'} {name}{' — ' + detail if detail else ''}")
        if not ok:
            failures.append(name)

    rng = np.random.default_rng(45)
    h, w = 240, 320
    img = np.full((h, w, 3), 246, np.uint8)
    for _ in range(40):  # panels and controls
        y, x = rng.integers(0, h - 20), rng.integers(0, w - 40)
        img[y:y + rng.integers(8, 20), x:x + rng.integers(20, 40)] = rng.integers(0, 256, 3)
    for y in range(6, h - 10, 14):  # text-like lines
        x = int(rng.integers(4, 40))
        glyphs = rng.random((9, int(rng.integers(80, w - x - 4)))) < 0.35
        img[y:y + 9, x:x + glyphs.shape[1]][glyphs] = 30
    none = np.zeros((h, w), bool)

    p, s, _ = score(img, img.copy(), none)
    check('identical image scores 100 % / 1.0', p == 100.0 and abs(s - 1.0) < 1e-9, f'{p:.2f} {s:.4f}')

    shifted = np.full_like(img, 246)
    shifted[:, 3:] = img[:, :-3]
    p, s, _ = score(img, shifted, none)
    check('3 px shift fails', p < PIXEL_MIN or s < SSIM_MIN, f'{p:.2f} {s:.4f}')

    region = {'x': 128, 'y': 90, 'w': 64, 'h': 60}  # 5 % of the image
    recoloured = img.copy()
    sl = (slice(region['y'], region['y'] + region['h']), slice(region['x'], region['x'] + region['w']))
    recoloured[sl] = (recoloured[sl].astype(np.int16) + 128) % 256
    p, s, _ = score(img, recoloured, none)
    check('recoloured 5 % region fails', (p < PIXEL_MIN or s < SSIM_MIN) and abs(p - 95.0) < 1e-6, f'{p:.2f} {s:.4f}')

    p, s, _ = score(img, recoloured, mask_array(w, h, [region]))
    check('mask over the recoloured region passes', p == 100.0 and abs(s - 1.0) < 1e-9, f'{p:.2f} {s:.4f}')
    elsewhere = dict(region, x=8, y=8)
    p, s, _ = score(img, recoloured, mask_array(w, h, [elsewhere]))
    check('mask elsewhere still fails', p < PIXEL_MIN or s < SSIM_MIN, f'{p:.2f} {s:.4f}')

    desk = np.zeros((300, 400, 3), np.uint8)
    desk[:] = (81, 101, 123)
    desk[:24] = (201, 211, 225)
    desk[34:234, 12:312] = img[:200, :300]
    check('window frame found on the desk', find_frame(desk) == (12, 34, 300, 200), str(find_frame(desk)))
    check('artboard without desk is one frame', find_frame(img) == (0, 0, w, h), str(find_frame(img)))

    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        Image.fromarray(img).save(tmp / 'Board.png')
        (tmp / 'app').mkdir()
        pair = {'id': 'x-light', 'artboard': str(tmp / 'Board.png'), 'masks': []}
        Image.fromarray(img).save(tmp / 'app' / 'x-light.png')
        check('missing sidecar fails', evaluate(pair, 'cafe', tmp)['reason'] == 'missing capture')
        (tmp / 'app' / 'x-light.json').write_text(json.dumps({'src_hash': 'cafe'}))
        r = evaluate(pair, 'cafe', tmp)
        check('fresh identical capture passes', r['status'] == 'PASS', r['reason'])
        check('heatmap written', (tmp / 'diff' / 'x-light.png').is_file())
        r = evaluate(pair, 'beef', tmp)
        check('sidecar hash differs → stale', r['status'] == 'FAIL' and r['reason'] == 'stale capture', r['reason'])
        crop_pair = dict(pair, crop=region, masks=[region])
        Image.fromarray(recoloured).save(tmp / 'app' / 'x-light.png')
        r = evaluate(crop_pair, 'cafe', tmp)
        check('crop scores only its area', r['status'] == 'PASS' and r['pixel'] == 100.0, f"{r['pixel']}")
        r = evaluate(dict(pair, crop=region), 'cafe', tmp)
        check('crop over a deviation fails', r['status'] == 'FAIL' and r['pixel'] == 0.0, f"{r['pixel']}")
        Image.fromarray(img).save(tmp / 'app' / 'x-light.png')
        other = tmp / 'other'
        code = gate([dict(pair, screen='x')], {'x'}, 'cafe', other, False)
        check('missing capture in another evidence dir fails', code == 1)
        check('report written to the evidence dir', (other / 'REPORT.md').is_file())
        (other / 'app').mkdir()
        for f in ('x-light.png', 'x-light.json'):
            (other / 'app' / f).write_bytes((tmp / 'app' / f).read_bytes())
        code = gate([dict(pair, screen='x')], {'x'}, 'cafe', other, False)
        check('captures read from the evidence dir pass', code == 0 and (other / 'diff' / 'x-light.png').is_file())

        # Regions (D64): the app's top strip is 6 px shorter, so everything right of the side column sits 6 px
        # higher; the side column stays put.
        shifted_app = np.full_like(img, 246)
        shifted_app[:, :60] = img[:, :60]
        shifted_app[:24, 60:] = (img[:24, 60:].astype(np.int16) + 128) % 256  # a different strip
        shifted_app[24:234, 60:] = img[30:240, 60:]
        Image.fromarray(shifted_app).save(tmp / 'app' / 'x-light.png')
        r = evaluate(pair, 'cafe', tmp)
        check('shifted content fails without regions', r['status'] == 'FAIL', f"{r['pixel']:.2f} {r['ssim']:.4f}")
        regions = [{'name': 'side', 'app': [0, 0, 60, 240], 'ref': [0, 0, 60, 240], 'reason': 'not moved'},
                   {'name': 'content', 'app': [60, 24, 260, 210], 'ref': [60, 30, 260, 210], 'reason': '6 px higher'}]
        exempt = [{'name': 'strip', 'app': [[60, 0, 260, 24]], 'ref': [[60, 0, 260, 30]], 'reason': 'redesigned strip'},
                  {'name': 'freed rows', 'app': [[60, 234, 260, 6]], 'reason': 'the content ends 6 px higher'}]
        region_pair = dict(pair, regions=regions, exempt=exempt)
        r = evaluate(region_pair, 'cafe', tmp)
        check('shifted content passes with regions', r['status'] == 'PASS' and r['pixel'] == 100.0
              and [g['pixel'] for g in r['regions']] == [100.0, 100.0], r['reason'])
        r = evaluate(dict(region_pair, exempt=exempt[:1]), 'cafe', tmp)
        check('area outside every region and not exempt fails',
              r['status'] == 'FAIL' and r['reason'] == 'app: 1560 px outside every region and not exempt', r['reason'])
        r = evaluate(dict(region_pair, regions=[dict(regions[1], ref=[60, 30, 260, 200])]), 'cafe', tmp)
        check('region boxes of different sizes fail', r['status'] == 'FAIL' and 'app box 260x210' in r['reason'], r['reason'])
        changed = shifted_app.copy()
        changed[100:140, 100:140] = (changed[100:140, 100:140].astype(np.int16) + 128) % 256
        Image.fromarray(changed).save(tmp / 'app' / 'x-light.png')
        r = evaluate(region_pair, 'cafe', tmp)
        check('a region whose content differs fails the union', r['status'] == 'FAIL' and r['reason'] == 'below threshold'
              and [g['name'] for g in r['warns']] == ['content'], f"{r['reason']} {r['pixel']:.2f}")
        patch = {'x': 100, 'y': 106, 'w': 40, 'h': 40, 'reason': 'patch', 'phase': 'test'}  # ref coordinates
        r = evaluate(dict(region_pair, masks=[patch]), 'cafe', tmp)
        check('mask moves into the region by its ref box', r['status'] == 'PASS', r['reason'])
        r = evaluate(dict(region_pair, masks=[dict(patch, regions=['side'])]), 'cafe', tmp)
        check('mask scoped to another region leaves it scored', r['status'] == 'FAIL', r['reason'])
        changed = shifted_app.copy()
        changed[100:120, 20:40] = (changed[100:120, 20:40].astype(np.int16) + 128) % 256
        Image.fromarray(changed).save(tmp / 'app' / 'x-light.png')
        r = evaluate(region_pair, 'cafe', tmp)
        check('a region under the thresholds is a WARN when the union passes', r['status'] == 'PASS'
              and [g['name'] for g in r['warns']] == ['side'] and r['pixel'] >= PIXEL_MIN and r['ssim'] >= SSIM_MIN,
              f"{r['reason']} {r['pixel']:.2f} {r['ssim']:.4f}")
        gate([dict(region_pair, screen='x', regions=[dict(regions[0], cause='recoloured patch'), regions[1]])],
             {'x'}, 'cafe', tmp, False)
        report = (tmp / 'REPORT.md').read_text()
        check('report lists the region scores and the WARN with its cause', '| side | 0,0,60,240 | 0,0,60,240 |' in report
              and '| x-light | side |' in report and 'recoloured patch |' in report and 'PASS · 1 WARN' in report)

    print('self-test', 'FAILED' if failures else 'passed')
    return 1 if failures else 0


# ---------------------------------------------------------------- main


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--screens', help='comma-separated fixture screens to gate (default: all)')
    ap.add_argument('--report-only', action='store_true', help='write diffs and REPORT.md, always exit 0')
    ap.add_argument('--self-test', action='store_true')
    ap.add_argument('--hash', action='store_true', help='print the current source hash')
    ap.add_argument('--frame', metavar='ID', help='print the capture viewport WxH of a pair')
    ap.add_argument('--evidence', type=Path, default=DEFAULT_EVIDENCE, metavar='DIR',
                    help='captures in DIR/app; diffs and REPORT.md written to DIR (default: %(default)s)')
    args = ap.parse_args(argv)

    if args.self_test:
        return self_test()
    if args.hash:
        print(src_hash())
        return 0
    pairs = json.loads(SCREENS.read_text())
    if args.frame:
        pair = next((p for p in pairs if p['id'] == args.frame), None)
        if pair is None:
            print(f'unknown pair {args.frame}', file=sys.stderr)
            return 2
        _, (_, _, w, h) = artboard_window(pair['artboard'])
        print(f'{w}x{h}')
        return 0

    selected = {p['screen'] for p in pairs}
    if args.screens:
        wanted = {s.strip() for s in args.screens.split(',') if s.strip()}
        unknown = wanted - selected
        if unknown:
            print(f"unknown screens: {', '.join(sorted(unknown))}", file=sys.stderr)
            return 2
        selected = wanted
    return gate(pairs, selected, src_hash(), args.evidence.resolve(), args.report_only)


def gate(pairs: list[dict], selected: set[str], current: str, evidence: Path, report_only: bool) -> int:
    """Scores every pair into `evidence` (diffs + REPORT.md); exit code 1 when a selected pair fails."""
    rows = [evaluate(p, current, evidence) for p in pairs]
    write_report(rows, current, evidence / 'REPORT.md')
    gated = [r for r, p in zip(rows, pairs) if p['screen'] in selected]
    for r in gated:
        pixel = '—' if r['pixel'] is None else f"{r['pixel']:6.2f}%"
        ssim = '—' if r['ssim'] is None else f"{r['ssim']:.3f}"
        warns = ''.join(f"  WARN {g['name']} {g['pixel']:.2f}%/{g['ssim']:.3f}" for g in r['warns'])
        print(f"{r['status']}  {r['id']:<26} pixel {pixel:>8}  ssim {ssim:>5}  {r['reason']}{warns}")
    failed = [r for r in gated if r['status'] != 'PASS']
    report = evidence / 'REPORT.md'
    shown = report.relative_to(ROOT) if report.is_relative_to(ROOT) else report
    print(f'{len(gated) - len(failed)} / {len(gated)} pass · report {shown}')
    return 0 if report_only or not failed else 1

if __name__ == '__main__':
    sys.exit(main())
