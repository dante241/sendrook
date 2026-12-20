#!/usr/bin/env python3
"""Contract checker for merging Rust integration-test binaries (python3 stdlib only).

Commands: snapshot, stats, compare, binaries, refs, measure, measure-compare, selftest.
Every failure lists the offending item and exits 1.
"""

import argparse
import contextlib
import io
import json
import os
import re
import shlex
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[6]
KINDS = {"lib", "bin", "test", "bench"}

# Binary table every package must match exactly: (package, target, path, required-features).
EXPECTED_BINARIES = sorted(
    [
        ("sendrook-engine", "it", "tests/it/main.rs", "-"),
        ("sendrook-engine", "runner", "tests/runner/main.rs", "-"),
        ("sendrook-engine", "layering", "tests/layering.rs", "-"),
        ("sendrook-engine", "acceptance", "tests/acceptance_m5a/main.rs", "acceptance"),
        ("sendrook-engine", "serial", "tests/serial/main.rs", "-"),
        ("sendrook-app", "it", "tests/it/main.rs", "-"),
        ("sendrook-app", "run_ipc", "tests/run_ipc/main.rs", "-"),
        ("sendrook-app", "acceptance", "tests/acceptance_m5a/main.rs", "acceptance"),
        ("sendrook-cli", "it", "tests/it/main.rs", "-"),
        ("sendrook-cli", "run_cli", "tests/run_cli/main.rs", "-"),
        ("sendrook-cli", "acceptance", "tests/acceptance_m5a/main.rs", "acceptance"),
        ("sendrook-import", "it", "tests/it/main.rs", "-"),
        ("sendrook-import", "acceptance", "tests/acceptance_m5a/main.rs", "acceptance"),
        ("sendrook-http", "it", "tests/it/main.rs", "-"),
        ("sendrook-http", "serial", "tests/serial/main.rs", "-"),
        ("sendrook-script", "it", "tests/it/main.rs", "-"),
        ("sendrook-script", "acceptance", "tests/acceptance_m5a/main.rs", "acceptance"),
        ("sendrook-auth", "it", "tests/it/main.rs", "-"),
        ("sendrook-auth", "acceptance", "tests/acceptance_m3b/main.rs", "acceptance"),
        ("sendrook-workspace", "it", "tests/it/main.rs", "-"),
        ("sendrook-model", "it", "tests/it/main.rs", "-"),
        ("sendrook-template", "it", "tests/it/main.rs", "-"),
        ("sendrook-i18n", "it", "tests/it/main.rs", "-"),
        ("sendrook-storage", "it", "tests/it/main.rs", "-"),
    ]
)

# Old test binaries whose test names stay unchanged: (package or "*", old binary) -> new binary.
KEPT_ROOTS = {
    ("sendrook-engine", "runner"): "runner",
    ("sendrook-engine", "layering"): "layering",
    ("sendrook-app", "run_ipc"): "run_ipc",
    ("sendrook-cli", "run_cli"): "run_cli",
    ("*", "acceptance_m5a"): "acceptance",
    ("sendrook-auth", "acceptance_m3b"): "acceptance",
}

MEASURE_JOBS = 6
MEASURE_PKG = "sendrook-engine"
MEASURE_CMD = ["cargo", "test", "-p", MEASURE_PKG, "--features", "acceptance", "--no-run", "-j", str(MEASURE_JOBS)]
BUILD_PROCS = {"rustc", "ld", "ld64", "clang", "cc"}
MEASURE_TOP = ("command", "jobs", "tree_sha", "runs", "min_real_s", "min_peak_rss_mb")
MEASURE_RUN = ("real_s", "peak_rss_mb", "loadavg", "swap_used_mb", "free_mb")


def err(*parts):
    print(*parts, file=sys.stderr)


def row_str(row):
    return "\t".join(row)


# ---------------------------------------------------------------- TSV snapshot files


def read_rows(path):
    """Return (rows, problems) for a snapshot TSV; rows keep file order, duplicates included."""
    rows, problems = [], []
    with open(path, encoding="utf-8") as fh:
        for no, line in enumerate(fh, 1):
            line = line.rstrip("\n")
            if not line:
                continue
            cols = line.split("\t")
            if len(cols) != 4 or not all(cols):
                problems.append(f"{path}:{no}: expected 4 non-empty columns: {line!r}")
                continue
            if cols[1] not in KINDS:
                problems.append(f"{path}:{no}: kind {cols[1]!r} not in {sorted(KINDS)}: {line!r}")
                continue
            rows.append(tuple(cols))
    return rows, problems


def cmd_stats(path):
    rows, problems = read_rows(path)
    if not rows and not problems:
        problems.append(f"{path}: empty snapshot")
    seen = set()
    for r in rows:
        if r in seen:
            problems.append(f"duplicate row: {row_str(r)}")
        seen.add(r)
    per_pkg, per_bin = {}, {}
    for pkg, kind, binary, _ in rows:
        per_pkg[pkg] = per_pkg.get(pkg, 0) + 1
        per_bin[(pkg, kind, binary)] = per_bin.get((pkg, kind, binary), 0) + 1
    for pkg in sorted(per_pkg):
        print(f"{pkg}\t{per_pkg[pkg]}")
        for (p, kind, binary), n in sorted(per_bin.items()):
            if p == pkg:
                print(f"  {kind}\t{binary}\t{n}")
    print(f"total\t{len(rows)} rows, {len(per_bin)} binaries, {len(per_pkg)} packages")
    for p in problems:
        err("FAIL", p)
    return 1 if problems else 0


# ---------------------------------------------------------------- compare


def expected_after(row):
    """Candidate AFTER rows for a BEFORE row under the name-mapping rule."""
    pkg, kind, binary, name = row
    if kind != "test":
        return [row]
    kept = KEPT_ROOTS.get((pkg, binary)) or KEPT_ROOTS.get(("*", binary))
    if kept:
        return [(pkg, kind, kept, name)]
    merged = [(pkg, kind, target, f"{binary}::{name}") for target in ("it", "serial")]
    if binary.startswith("acceptance_"):
        # A nested acceptance suite; a top-level `acceptance_*.rs` file may instead land in `it`.
        return [(pkg, kind, "acceptance", f"{binary[len('acceptance_'):]}::{name}")] + merged
    return merged


def cmd_compare(before_path, after_path, packages):
    before, p1 = read_rows(before_path)
    after, p2 = read_rows(after_path)
    problems = p1 + p2
    if packages:
        wanted = set(packages)
        before = [r for r in before if r[0] in wanted]
        after = [r for r in after if r[0] in wanted]
    if not before:
        problems.append(f"{before_path}: no rows" + (f" for {', '.join(packages)}" if packages else ""))

    after_count = {}
    for r in after:
        after_count[r] = after_count.get(r, 0) + 1
    claimed = {}
    unpaired_before = []
    for r in before:
        hits = [c for c in expected_after(r) if c in after_count]
        if not hits:
            unpaired_before.append((r, expected_after(r)))
        for c in hits:
            claimed.setdefault(c, []).append(r)

    dup_after = []
    for r, n in sorted(after_count.items()):
        if n > 1:
            dup_after.append((r, f"appears {n} times in {after_path}"))
        elif len(claimed.get(r, [])) > 1:
            dup_after.append((r, "claimed by " + "; ".join(row_str(b) for b in claimed[r])))
    for r in before:
        hits = [c for c in expected_after(r) if c in after_count]
        if len(hits) > 1:
            dup_after.append((hits[1], f"second candidate for {row_str(r)}"))
    unpaired_after = sorted(r for r in after_count if r not in claimed)

    pkgs = sorted({r[0] for r in before} | {r[0] for r in after})
    for pkg in pkgs:
        b = sum(1 for r in before if r[0] == pkg)
        a = sum(1 for r in after if r[0] == pkg)
        print(f"{pkg}\tbefore {b}\tafter {a}")
    print(f"total\tbefore {len(before)}\tafter {len(after)}")

    for r, cands in unpaired_before:
        problems.append(
            f"before row without after row: {r[0]}\t{r[2]}\t{r[3]} (expected one of: "
            + "; ".join(row_str(c) for c in cands)
            + ")"
        )
    for r, why in dup_after:
        problems.append(f"duplicated after row: {r[0]}\t{r[2]}\t{r[3]} ({why})")
    for r in unpaired_after:
        problems.append(f"after row without before row: {r[0]}\t{r[2]}\t{r[3]}")
    for p in problems:
        err("FAIL", p)
    return 1 if problems else 0


# ---------------------------------------------------------------- cargo helpers


def cargo_metadata():
    out = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        cwd=ROOT,
        check=True,
        stdout=subprocess.PIPE,
    ).stdout
    return json.loads(out)


def test_targets_from_metadata(meta):
    """Sorted (package, target, path, required-features) for every target of kind `test`."""
    rows = []
    for pkg in meta["packages"]:
        base = os.path.dirname(pkg["manifest_path"])
        for t in pkg["targets"]:
            if "test" in t["kind"]:
                feats = ",".join(t.get("required-features") or []) or "-"
                rows.append((pkg["name"], t["name"], os.path.relpath(t["src_path"], base), feats))
    return sorted(rows)


def package_name(package_id):
    if "#" in package_id:
        url, frag = package_id.split("#", 1)
        if "@" in frag:
            return frag.split("@", 1)[0]
        return url.rstrip("/").rsplit("/", 1)[-1]
    return package_id.split(" ", 1)[0]


def target_kind(kinds):
    for k in ("test", "bench", "bin"):
        if k in kinds:
            return k
    if set(kinds) & {"lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"}:
        return "lib"
    return None


# ---------------------------------------------------------------- snapshot


def cmd_snapshot(out, all_features, packages):
    cmd = ["cargo", "test"]
    cmd += [x for p in packages for x in ("-p", p)] if packages else ["--workspace"]
    if all_features:
        cmd.append("--all-features")
    cmd += ["--no-run", "--message-format=json"]
    err("+", " ".join(cmd))
    proc = subprocess.run(cmd, cwd=ROOT, stdout=subprocess.PIPE)
    if proc.returncode != 0:
        err(f"FAIL build: `{' '.join(cmd)}` exited {proc.returncode}")
        return 1
    exes, problems = {}, []
    for line in proc.stdout.decode("utf-8", "replace").splitlines():
        if not line.startswith("{"):
            continue
        msg = json.loads(line)
        if msg.get("reason") != "compiler-artifact" or not msg.get("executable"):
            continue
        if not msg.get("profile", {}).get("test"):
            continue
        kind = target_kind(msg["target"]["kind"])
        pkg = package_name(msg["package_id"])
        if kind is None:
            problems.append(f"{pkg}\t{msg['target']['name']}: unsupported target kind {msg['target']['kind']}")
            continue
        pkg_dir = os.path.dirname(msg["manifest_path"]) if msg.get("manifest_path") else str(ROOT)
        exes[msg["executable"]] = (pkg, kind, msg["target"]["name"], pkg_dir)

    rows = []
    for exe, (pkg, kind, binary, pkg_dir) in sorted(exes.items(), key=lambda kv: kv[1]):
        env = dict(os.environ, CARGO_MANIFEST_DIR=pkg_dir)
        res = subprocess.run([exe, "--list"], cwd=pkg_dir, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        if res.returncode != 0:
            problems.append(
                f"{pkg}\t{binary}: `{exe} --list` exited {res.returncode}: "
                + res.stderr.decode("utf-8", "replace").strip()[-500:]
            )
            continue
        for line in res.stdout.decode("utf-8", "replace").splitlines():
            if line.endswith(": test") or line.endswith(": bench"):
                rows.append((pkg, kind, binary, line.rsplit(": ", 1)[0]))
    for p in problems:
        err("FAIL", p)
    if problems:
        return 1
    rows.sort()
    Path(out).parent.mkdir(parents=True, exist_ok=True)
    with open(out, "w", encoding="utf-8") as fh:
        fh.writelines(row_str(r) + "\n" for r in rows)
    err(f"wrote {out}: {len(rows)} rows from {len(exes)} executables")
    return 0


# ---------------------------------------------------------------- binaries


def check_binaries(rows):
    for r in rows:
        print(row_str(r))
    engine = sum(1 for r in rows if r[0] == "sendrook-engine")
    err(f"test targets: sendrook-engine {engine}, total {len(rows)}")
    have = {(r[0], r[1]): r for r in rows}
    want = {(r[0], r[1]): r for r in EXPECTED_BINARIES}
    problems = []
    for key in sorted(want.keys() - have.keys()):
        problems.append(f"missing: {row_str(want[key])}")
    for key in sorted(have.keys() - want.keys()):
        problems.append(f"extra: {row_str(have[key])}")
    for key in sorted(want.keys() & have.keys()):
        if want[key] != have[key]:
            problems.append(f"differs: have {row_str(have[key])} want {row_str(want[key])}")
    for p in problems:
        err("FAIL", p)
    return 1 if problems else 0


def cmd_binaries():
    return check_binaries(test_targets_from_metadata(cargo_metadata()))


# ---------------------------------------------------------------- refs

CARGO_TEST_RE = re.compile(r"\bcargo(?:\s+\+\S+)?\s+test(?=[\s`]|$)")
# A comma ends a command only as prose punctuation, not inside `--features a,b`.
TERMINATOR_RE = re.compile(r"`|,(?=\s|$)|\)|\||&&|;")
VALUE_FLAGS = {
    "-p", "--package", "--test", "--features", "-F", "--target-dir", "-j", "--jobs", "--bin",
    "--example", "--bench", "--manifest-path", "--target", "--profile", "--exclude", "--color",
    "--message-format", "-Z", "--config", "--lockfile-path", "--timings",
}


def is_placeholder(tok):
    return ("<" in tok and ">" in tok) or any(c in tok for c in "${}") or "…" in tok or "..." in tok


def parse_cargo_tests(line):
    """Yield one dict per `cargo test …` command found in a line."""
    for m in CARGO_TEST_RE.finditer(line):
        rest = line[m.end():]
        t = TERMINATOR_RE.search(rest)
        seg = rest[: t.start()] if t else rest
        try:
            toks = shlex.split(seg)
        except ValueError:  # an unbalanced quote, e.g. a command inside a Rust string literal
            toks = [t.strip("\"'") for t in seg.split()]
        cmd = {"packages": [], "tests": [], "features": [], "all_features": False, "filter": None, "exact": "--exact" in toks}
        i = 0
        while i < len(toks):
            tok = toks[i]
            if tok == "--":
                break
            if tok.startswith("-"):
                flag, eq, val = tok.partition("=")
                if flag in VALUE_FLAGS:
                    if not eq:
                        i += 1
                        val = toks[i] if i < len(toks) else ""
                    if flag in ("-p", "--package"):
                        cmd["packages"].append(val)
                    elif flag == "--test":
                        cmd["tests"].append(val.rstrip("."))
                    elif flag in ("--features", "-F"):
                        cmd["features"] += [f.split("/")[-1] for f in re.split(r"[,\s]+", val) if f]
                elif flag == "--all-features":
                    cmd["all_features"] = True
            elif cmd["filter"] is None:
                cmd["filter"] = tok.rstrip(".") if not tok.endswith("..") else tok
            i += 1
        yield cmd


def default_ref_files():
    files = []
    for d in (".omp/rules", ".omp/skills", ".github", "docs/knowledge", "app/src-tauri/tests"):
        files += [p for p in (ROOT / d).rglob("*") if p.is_file()]
    for crate_tests in ROOT.glob("crates/**/tests"):
        files += [p for p in crate_tests.rglob("*") if p.is_file()]
    for f in ("ARCHITECTURE.md", "AGENTS.md"):
        if (ROOT / f).is_file():
            files.append(ROOT / f)
    files += [
        p for p in (ROOT / "agents/planning/sendrook/phases").glob("*/*.steps") if not p.parent.name.startswith("M12T-")
    ]
    return sorted(set(files))


def expand_paths(paths):
    files = []
    for p in paths:
        p = Path(p)
        files += sorted(x for x in p.rglob("*") if x.is_file()) if p.is_dir() else [p]
    return files


def read_text(path):
    data = path.read_bytes()
    if b"\0" in data[:8192]:
        return None
    return data.decode("utf-8", "replace")


def cmd_refs(paths, list_path, targets):
    """targets: {package: set(test target names)}."""
    listing = None
    problems = []
    if list_path:
        rows, problems = read_rows(list_path)
        listing = {}
        for pkg, kind, binary, name in rows:
            if kind == "test":
                listing.setdefault((pkg, binary), []).append(name)
    files = expand_paths(paths) if paths else default_ref_files()
    checked = 0
    for f in files:
        text = read_text(f)
        if text is None:
            continue
        shown = str(f) if paths else os.path.relpath(f, ROOT)
        for no, line in enumerate(text.splitlines(), 1):
            for cmd in parse_cargo_tests(line):
                tests = [t for t in cmd["tests"] if t and not is_placeholder(t)]
                if not tests:
                    continue
                checked += 1
                where = f"{shown}:{no}"
                pkgs = [p for p in cmd["packages"] if not is_placeholder(p)]
                scope = pkgs or sorted(targets)
                if "acceptance" in tests and not (cmd["all_features"] or "acceptance" in cmd["features"]):
                    problems.append(f"{where}: --test acceptance without --features acceptance or --all-features")
                pairs = []
                for t in tests:
                    owners = [p for p in scope if t in targets.get(p, ())]
                    if not owners:
                        problems.append(
                            f"{where}: --test {t}: no such test target in {', '.join(pkgs) if pkgs else 'any package'}"
                        )
                    pairs += [(p, t) for p in owners]
                if listing is None or not pairs:
                    continue
                flt = cmd["filter"]
                if flt is None:
                    for p, t in pairs:
                        if not listing.get((p, t)):
                            problems.append(f"{where}: --test {t} ({p}) has no test in {list_path}")
                elif not is_placeholder(flt):
                    names = [n for pt in pairs for n in listing.get(pt, [])]
                    hit = any((n == flt) if cmd["exact"] else (flt in n) for n in names)
                    if not hit:
                        problems.append(
                            f"{where}: --test {','.join(t for _, t in pairs)} filter {flt!r}"
                            + (" (--exact)" if cmd["exact"] else "")
                            + f" selects 0 tests in {list_path}"
                        )
    print(f"refs: {len(files)} files, {checked} `cargo test --test` commands checked")
    for p in problems:
        err("FAIL", p)
    return 1 if problems else 0


def targets_from_metadata():
    targets = {}
    for pkg, target, _, _ in test_targets_from_metadata(cargo_metadata()):
        targets.setdefault(pkg, set()).add(target)
    return targets


# ---------------------------------------------------------------- measure


def swap_used_mb():
    out = subprocess.run(["sysctl", "vm.swapusage"], stdout=subprocess.PIPE, check=True, text=True).stdout
    m = re.search(r"used = ([\d.]+)([MG])", out)
    return round(float(m.group(1)) * (1024 if m.group(2) == "G" else 1), 1)


def free_mb():
    out = subprocess.run(["vm_stat"], stdout=subprocess.PIPE, check=True, text=True).stdout
    page = int(re.search(r"page size of (\d+) bytes", out).group(1))
    pages = sum(int(re.search(rf"{k}:\s+(\d+)", out).group(1)) for k in ("Pages free", "Pages speculative"))
    return round(pages * page / 1048576, 1)


def build_rss_mb():
    out = subprocess.run(["ps", "-A", "-o", "rss=,ucomm="], stdout=subprocess.PIPE, text=True).stdout
    kb = 0
    for line in out.splitlines():
        parts = line.split(None, 1)
        if len(parts) == 2 and parts[1].strip() in BUILD_PROCS:
            kb += int(parts[0])
    return kb / 1024


def tree_sha():
    sha = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, stdout=subprocess.PIPE, text=True, check=True).stdout.strip()
    dirty = subprocess.run(["git", "status", "--porcelain"], cwd=ROOT, stdout=subprocess.PIPE, text=True, check=True).stdout.strip()
    return sha + ("-dirty" if dirty else "")


def cmd_measure(out, runs):
    result = {"command": " ".join(MEASURE_CMD), "jobs": MEASURE_JOBS, "tree_sha": tree_sha(), "runs": []}
    for n in range(1, runs + 1):
        clean = ["cargo", "clean", "-p", MEASURE_PKG]
        err(f"run {n}/{runs}: +", " ".join(clean))
        if subprocess.run(clean, cwd=ROOT).returncode != 0:
            err("FAIL", " ".join(clean))
            return 1
        sample = {"loadavg": round(os.getloadavg()[0], 2), "swap_used_mb": swap_used_mb(), "free_mb": free_mb()}
        err(f"run {n}/{runs}: +", result["command"])
        peak = [0.0]
        start = time.monotonic()
        proc = subprocess.Popen(MEASURE_CMD, cwd=ROOT)

        def poll():
            while proc.poll() is None:
                peak[0] = max(peak[0], build_rss_mb())
                time.sleep(0.5)

        sampler = threading.Thread(target=poll, daemon=True)
        sampler.start()
        code = proc.wait()
        real = time.monotonic() - start
        sampler.join()
        if code != 0:
            err(f"FAIL: `{result['command']}` exited {code}")
            return 1
        run = {"real_s": round(real, 2), "peak_rss_mb": round(peak[0], 1), **sample}
        err(f"run {n}/{runs}: {run}")
        result["runs"].append(run)
    result["min_real_s"] = min(r["real_s"] for r in result["runs"])
    result["min_peak_rss_mb"] = min(r["peak_rss_mb"] for r in result["runs"])
    Path(out).parent.mkdir(parents=True, exist_ok=True)
    Path(out).write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result, indent=2))
    return 0


def cmd_measure_compare(before_path, after_path):
    problems, data = [], []
    for path in (before_path, after_path):
        d = json.loads(Path(path).read_text(encoding="utf-8"))
        data.append(d)
        problems += [f"{path}: missing field {k}" for k in MEASURE_TOP if k not in d]
        runs = d.get("runs")
        if not isinstance(runs, list) or not runs:
            problems.append(f"{path}: runs must be a non-empty list")
            continue
        for i, r in enumerate(runs):
            problems += [f"{path}: runs[{i}] missing field {k}" for k in MEASURE_RUN if k not in r]
    if not problems:
        before, after = data
        for key in ("min_real_s", "min_peak_rss_mb"):
            b, a = before[key], after[key]
            pct = (a - b) / b * 100 if b else float("inf")
            print(f"{key}\tbefore {b}\tafter {a}\t{pct:+.1f}%")
            if not a < b:
                problems.append(f"{key} did not drop: before {b}, after {a}")
    for p in problems:
        err("FAIL", p)
    return 1 if problems else 0


# ---------------------------------------------------------------- selftest


def capture(fn, *args):
    out, errs = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(errs):
        code = fn(*args)
    return code, out.getvalue() + errs.getvalue()


def cmd_selftest():
    with tempfile.TemporaryDirectory(prefix="m12t-selftest.") as tmp:
        return selftest_in(Path(tmp))


def selftest_in(tmp):
    failures = []

    def write(name, text):
        p = tmp / name
        p.write_text(text, encoding="utf-8")
        return p

    def tsv(name, rows):
        return write(name, "".join("\t".join(r) + "\n" for r in rows))

    def expect(label, want, fn, *args, must=()):
        code, out = capture(fn, *args)
        ok = code == want and all(s in out for s in must)
        print(f"{'ok  ' if ok else 'FAIL'} {label} (exit {code}, want {want})")
        if not ok:
            failures.append(label)
            print("   " + out.replace("\n", "\n   "))

    E = "sendrook-engine"
    before_rows = [
        (E, "test", "runner", "a::b"),
        (E, "test", "history_api", "x"),
        (E, "test", "acceptance_m1", "engine::z"),
        (E, "test", "acceptance_m5a", "m10::q"),
        (E, "test", "transform", "y"),
        (E, "lib", "sendrook_engine", "unit::t"),
        ("sendrook-model", "test", "ids", "parse"),
    ]
    after_rows = [
        (E, "test", "runner", "a::b"),
        (E, "test", "it", "history_api::x"),
        (E, "test", "acceptance", "m1::engine::z"),
        (E, "test", "acceptance", "m10::q"),
        (E, "test", "serial", "transform::y"),
        (E, "lib", "sendrook_engine", "unit::t"),
        ("sendrook-model", "test", "it", "ids::parse"),
    ]
    before = tsv("before.tsv", before_rows)
    expect("compare: prefix mapping + kept roots", 0, cmd_compare, before, tsv("after.tsv", after_rows), [])
    expect("compare: -p filters both files", 0, cmd_compare, before,
           tsv("after-p.tsv", [r for r in after_rows if r[0] == E]), [E])
    expect("compare: dropped row", 1, cmd_compare, before,
           tsv("dropped.tsv", after_rows[1:]), [], must=("a::b",))
    expect("compare: duplicated row", 1, cmd_compare, before,
           tsv("dup.tsv", after_rows + [after_rows[0]]), [], must=("duplicated", "a::b"))
    expect("compare: unpaired after row", 1, cmd_compare, before,
           tsv("extra.tsv", after_rows + [(E, "test", "runner", "a::b_unpaired")]), [], must=("a::b_unpaired",))
    expect("compare: merged name without prefix", 1, cmd_compare, before,
           tsv("noprefix.tsv", [(E, "test", "it", "x") if r[3] == "history_api::x" else r for r in after_rows]), [],
           must=("history_api::x",))

    expect("stats: empty file", 1, cmd_stats, write("empty.tsv", ""))
    expect("stats: valid file", 0, cmd_stats, before)
    expect("stats: duplicate row", 1, cmd_stats, tsv("dupstats.tsv", before_rows + before_rows[:1]))
    expect("stats: bad kind", 1, cmd_stats, write("badkind.tsv", "p\tdoc\tb\tn\n"))

    targets = {
        E: {"it", "runner", "layering", "acceptance", "serial"},
        "sendrook-model": {"it"},
        "a": {"runner"},
        "b": {"it"},
        "c": {"one", "two"},
    }
    listing = tsv("list.tsv", [
        (E, "test", "acceptance", "m12c::ac01_x"),
        (E, "test", "runner", "git_init::init_x"),
        ("sendrook-model", "test", "it", "ids::parse"),
        ("a", "test", "runner", "r::t"),
        ("b", "test", "it", "x::y"),
        ("c", "test", "one", "q::q"),
        ("c", "test", "two", "q::w"),
    ])
    cases = [
        ("refs: stale target", 1,
         "cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m12c::\n",
         ("stale.steps:1", "acceptance_m5a")),
        ("refs: filter with 0 hits", 1, "cargo test -p sendrook-model --test it no_such_test\n", ("nohit.steps:1",)),
        ("refs: --test acceptance without feature", 1, "x\ncargo test -p sendrook-engine --test acceptance m12c::\n",
         ("nofeature.steps:2",)),
        ("refs: placeholder ignored", 0,
         "cargo test -p <crate> --test <bin> <filter>\ncargo test -p sendrook-engine --test it m<N>::\n", ()),
        ("refs: two commands in markdown prose", 0,
         "Run `cargo test -p a --test runner` (modules r) and `cargo test -p b --test it x::` here.\n", ()),
        ("refs: --test a --test b", 0, "cargo test -p c --test one --test two\n", ()),
        ("refs: --test=x and feature list", 0,
         "cargo test -p sendrook-engine --features=fault-injection,acceptance --test=acceptance m12c::, then more\n", ()),
        ("refs: feature list without acceptance", 1,
         "cargo test -p sendrook-engine --features=fault-injection,mock --test=acceptance m12c::\n", ("eqneg.steps:1",)),
        ("refs: --exact matches whole name", 1,
         "cargo test -p sendrook-engine --test runner git_init -- --exact\n", ("exact.steps:1",)),
        ("refs: filter after -- is not checked", 0,
         "cargo test -p sendrook-engine --test runner -- git_init::init_x --exact\n", ()),
        ("refs: package-less target", 0, "cargo test --test runner r::\n", ()),
    ]
    for (label, want, text, must), name in zip(
        cases,
        ["stale", "nohit", "nofeature", "placeholder", "markdown", "two", "eq", "eqneg", "exact", "dashdash", "nopkg"],
    ):
        expect(label, want, cmd_refs, [str(write(f"{name}.steps", text))], listing, targets, must=must)

    expect("binaries: exact table", 0, check_binaries, list(EXPECTED_BINARIES))
    expect("binaries: missing + extra row", 1, check_binaries,
           EXPECTED_BINARIES[1:] + [(E, "acceptance_m1", "tests/acceptance_m1/main.rs", "acceptance")],
           must=("missing", "extra", "acceptance_m1"))

    run = {k: 1 for k in MEASURE_RUN}
    good = {"command": "c", "jobs": 6, "tree_sha": "s", "runs": [run, run], "min_real_s": 100, "min_peak_rss_mb": 4000}
    better = dict(good, min_real_s=50, min_peak_rss_mb=3000)
    mb, ma = write("mb.json", json.dumps(good)), write("ma.json", json.dumps(better))
    expect("measure-compare: both drop", 0, cmd_measure_compare, mb, ma)
    expect("measure-compare: no drop", 1, cmd_measure_compare, ma, mb)
    expect("measure-compare: missing field", 1, cmd_measure_compare, mb,
           write("mx.json", json.dumps({k: v for k, v in better.items() if k != "tree_sha"})), must=("tree_sha",))

    print(f"selftest: {len(failures)} failed" if failures else "selftest: all cases passed")
    return 1 if failures else 0


# ---------------------------------------------------------------- CLI


def main(argv):
    ap = argparse.ArgumentParser(prog="m12t.py", description=__doc__)
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("snapshot")
    s.add_argument("--out", required=True)
    s.add_argument("--all-features", action="store_true")
    s.add_argument("-p", dest="packages", action="append", default=[])
    sub.add_parser("stats").add_argument("file")
    c = sub.add_parser("compare")
    c.add_argument("before")
    c.add_argument("after")
    c.add_argument("-p", dest="packages", action="append", default=[])
    sub.add_parser("binaries")
    r = sub.add_parser("refs")
    r.add_argument("--list", dest="list_path")
    r.add_argument("paths", nargs="*")
    m = sub.add_parser("measure")
    m.add_argument("--out", required=True)
    m.add_argument("--runs", type=int, default=2)
    mc = sub.add_parser("measure-compare")
    mc.add_argument("before")
    mc.add_argument("after")
    sub.add_parser("selftest")
    a = ap.parse_args(argv)

    if a.cmd == "snapshot":
        return cmd_snapshot(a.out, a.all_features, a.packages)
    if a.cmd == "stats":
        return cmd_stats(a.file)
    if a.cmd == "compare":
        return cmd_compare(a.before, a.after, a.packages)
    if a.cmd == "binaries":
        return cmd_binaries()
    if a.cmd == "refs":
        return cmd_refs(a.paths, a.list_path, targets_from_metadata())
    if a.cmd == "measure":
        return cmd_measure(a.out, a.runs)
    if a.cmd == "measure-compare":
        return cmd_measure_compare(a.before, a.after)
    return cmd_selftest()


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
