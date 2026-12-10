#!/usr/bin/env python3
"""Mockup fidelity gate for the fixture screens.

Compares each app capture `<evidence>/app/<id>.png` with the window of its design artboard
(`docs/design/sendrook-ui/screens/<Artboard>.png`) listed in `tools/fidelity/screens.json`, on the
part of the window that no mask covers. A pair passes when at least 98 % of those pixels are within
16/255 on every channel and the mean grey SSIM over 16 px blocks is at least 0.95.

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
        covered[max(m['y'], 0):m['y'] + m['h'], max(m['x'], 0):m['x'] + m['w']] = True
    return covered


def grey(a: np.ndarray) -> np.ndarray:
    return a[..., :3].astype(np.float64) @ np.array([0.299, 0.587, 0.114])


def block_ssim(ref: np.ndarray, app: np.ndarray, covered: np.ndarray) -> float:
    """Mean SSIM of 16 px blocks of grey, each over its unmasked pixels; blocks over half masked are skipped."""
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
        return 1.0
    gx, gy, v, n = gx[keep], gy[keep], v[keep], n[keep]
    mx, my = (gx * v).sum(1) / n, (gy * v).sum(1) / n
    dx, dy = gx - mx[:, None], gy - my[:, None]
    vx, vy = (dx * dx * v).sum(1) / n, (dy * dy * v).sum(1) / n
    cov = (dx * dy * v).sum(1) / n
    c1, c2 = (0.01 * 255) ** 2, (0.03 * 255) ** 2
    s = ((2 * mx * my + c1) * (2 * cov + c2)) / ((mx * mx + my * my + c1) * (vx + vy + c2))
    return float(s.mean())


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


def evaluate(pair: dict, current_hash: str, evidence: Path) -> dict:
    """Scores one pair and writes its heatmap; `status` is PASS or FAIL with `reason`."""
    ref, (_, _, w, h) = artboard_window(pair['artboard'])
    row = {'id': pair['id'], 'artboard': Path(pair['artboard']).stem, 'pixel': None, 'ssim': None,
           'status': 'FAIL', 'reason': '', 'masks': pair['masks']}
    shot, sidecar = evidence / 'app' / f"{pair['id']}.png", evidence / 'app' / f"{pair['id']}.json"
    if not shot.is_file() or not sidecar.is_file():
        row['reason'] = 'missing capture'
        return row
    app = load_rgb(shot)
    if app.shape[:2] != (h, w):
        row['reason'] = f'capture is {app.shape[1]}x{app.shape[0]}, window is {w}x{h}'
        return row
    x, y, cw, ch = crop_box(pair, w, h)
    covered = mask_array(w, h, pair['masks'])[y:y + ch, x:x + cw]
    ref, app = ref[y:y + ch, x:x + cw], app[y:y + ch, x:x + cw]
    pixel, ssim, diff = score(ref, app, covered)
    row['pixel'], row['ssim'] = pixel, ssim
    (evidence / 'diff').mkdir(parents=True, exist_ok=True)
    heatmap(app, diff, covered).quantize(colors=64).save(evidence / 'diff' / f"{pair['id']}.png", optimize=True)
    if json.loads(sidecar.read_text()).get('src_hash') != current_hash:
        row['reason'] = 'stale capture'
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


def write_report(rows: list[dict], current_hash: str, path: Path) -> None:
    passed = sum(r['status'] == 'PASS' for r in rows)
    out = [
        '# Mockup fidelity',
        '',
        'Written by `python3 tools/fidelity/compare.py`; captures by `tools/fidelity/capture.js`.',
        f'Gate per pair: ≥ {PIXEL_MIN:g} % of unmasked window pixels within {PIXEL_TOLERANCE}/255 on every '
        f'channel and mean grey SSIM over {BLOCK} px blocks ≥ {SSIM_MIN}. Masks list reason and phase; '
        'heatmaps in `diff/` hatch masked areas.',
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
        images = f"[app](app/{r['id']}.png) · [diff](diff/{r['id']}.png)" if r['pixel'] is not None else '—'
        out.append(f"| {r['id']} | {r['artboard']} | {pixel} | {ssim} | {result} | {images} | {mask_summary(r['masks'])} |")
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
        print(f"{r['status']}  {r['id']:<26} pixel {pixel:>8}  ssim {ssim:>5}  {r['reason']}")
    failed = [r for r in gated if r['status'] != 'PASS']
    report = evidence / 'REPORT.md'
    shown = report.relative_to(ROOT) if report.is_relative_to(ROOT) else report
    print(f'{len(gated) - len(failed)} / {len(gated)} pass · report {shown}')
    return 0 if report_only or not failed else 1

if __name__ == '__main__':
    sys.exit(main())
