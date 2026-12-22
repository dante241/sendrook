"""Tests for tools/release/release.py (python3 stdlib only, no network).

Covers: AC-12.g (release.py part), AC-12.h, AC-13.a-d, AC-14.a-d.

Run: python3 -m unittest discover -s tools/release -p test_release.py -v
"""

import hashlib
import json
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import unittest
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
SCRIPT = HERE / "release.py"

BREW_TARGETS = (
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-unknown-linux-gnu",
)
URL_BASE = "https://github.com/dante241/sendrook/releases/download"


def run(*args, cwd=REPO):
    return subprocess.run(
        [sys.executable, str(SCRIPT), *map(str, args)],
        cwd=cwd,
        capture_output=True,
        text=True,
        timeout=60,
    )


def write_manifest(path: Path, version: str) -> Path:
    path.write_text(
        "[workspace]\n"
        'members = ["crates/*"]\n'
        'resolver = "3"\n\n'
        "[workspace.package]\n"
        f'version = "{version}"\n'
        'edition = "2024"\n'
        'license = "MIT OR Apache-2.0"\n\n'
        "[workspace.dependencies]\n"
        'serde = { version = "9.9.9" }\n',
        encoding="utf-8",
    )
    return path


def write_package_json(path: Path, version: str) -> Path:
    path.write_text(
        json.dumps({"name": "sendrook-ui", "private": True, "version": version}, indent=2),
        encoding="utf-8",
    )
    return path


class Tmp(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="sendrook-release-test-"))
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)


class CheckTag(Tmp):
    def fixtures(self, manifest_version="0.1.0", package_version="0.1.0"):
        manifest = write_manifest(self.tmp / "Cargo.toml", manifest_version)
        package = write_package_json(self.tmp / "package.json", package_version)
        return ["--manifest", manifest, "--package-json", package]

    def test_ac12_g_matching_tag_exits_zero(self):
        r = run("check-tag", "v0.1.0", *self.fixtures())
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_ac12_h_prerelease_tag_rejected(self):
        r = run("check-tag", "v0.1.0-rc.1", *self.fixtures())
        self.assertEqual(r.returncode, 1)
        self.assertIn("pre-release", r.stderr)

    def test_ac12_h_prerelease_workspace_version_rejected(self):
        r = run("check-tag", "v0.1.0-rc.1", *self.fixtures("0.1.0-rc.1", "0.1.0-rc.1"))
        self.assertEqual(r.returncode, 1)
        self.assertIn("pre-release", r.stderr)

    def test_ac12_h_tag_version_mismatch_names_both(self):
        r = run("check-tag", "v0.2.0", *self.fixtures())
        self.assertEqual(r.returncode, 1)
        self.assertIn("v0.2.0", r.stderr)
        self.assertIn("0.1.0", r.stderr)

    def test_ac12_h_tag_without_v_prefix_rejected(self):
        r = run("check-tag", "0.1.0", *self.fixtures())
        self.assertEqual(r.returncode, 1)

    def test_ac12_h_package_json_mismatch_rejected(self):
        r = run("check-tag", "v0.1.0", *self.fixtures("0.1.0", "0.0.9"))
        self.assertEqual(r.returncode, 1)
        self.assertIn("package.json", r.stderr)

    def test_ac12_g_defaults_read_root_manifest_and_ui_package_json(self):
        version = tomllib.loads((REPO / "Cargo.toml").read_text(encoding="utf-8"))[
            "workspace"
        ]["package"]["version"]
        ui_version = json.loads((REPO / "app" / "ui" / "package.json").read_text(encoding="utf-8"))[
            "version"
        ]
        ok = run("check-tag", f"v{version}")
        expected = 0 if ("-" not in version and ui_version == version) else 1
        self.assertEqual(ok.returncode, expected, ok.stderr)

        bad = run("check-tag", "v999.0.0")
        self.assertEqual(bad.returncode, 1)
        self.assertIn("v999.0.0", bad.stderr)
        self.assertIn(version, bad.stderr)


class Package(Tmp):
    BIN_BYTES = b"#!/bin/sh\necho 'sendrook 0.1.0'\n"

    def fake_bin(self, name="sendrook") -> Path:
        path = self.tmp / "build" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(self.BIN_BYTES)
        path.chmod(0o755)
        return path

    def out_dir(self) -> Path:
        out = self.tmp / "dist"
        out.mkdir()
        return out

    def assert_sha_file(self, archive: Path):
        sha_file = archive.with_name(archive.name + ".sha256")
        self.assertTrue(sha_file.is_file(), sha_file)
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        self.assertEqual(sha_file.read_text(encoding="utf-8"), f"{digest}  {archive.name}\n")
        self.assertRegex(digest, r"^[0-9a-f]{64}$")

    def test_ac13_a_tarball_contains_binary_and_licenses_at_root(self):
        out = self.out_dir()
        r = run(
            "package",
            "--target", "aarch64-apple-darwin",
            "--version", "0.1.0",
            "--bin", self.fake_bin(),
            "--out", out,
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        archive = out / "sendrook-0.1.0-aarch64-apple-darwin.tar.gz"
        self.assertTrue(archive.is_file())
        self.assertEqual(Path(r.stdout.strip()).resolve(), archive.resolve())

        with tarfile.open(archive, "r:gz") as tar:
            members = {m.name: m for m in tar.getmembers()}
            self.assertEqual(set(members), {"sendrook", "LICENSE-MIT", "LICENSE-APACHE"})
            binary = members["sendrook"]
            self.assertTrue(binary.isfile())
            self.assertEqual(binary.mode & 0o777, 0o755)
            self.assertEqual(tar.extractfile(binary).read(), self.BIN_BYTES)

    def test_ac13_b_sha256_sidecar_matches_archive(self):
        out = self.out_dir()
        r = run(
            "package",
            "--target", "aarch64-apple-darwin",
            "--version", "0.1.0",
            "--bin", self.fake_bin(),
            "--out", out,
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assert_sha_file(out / "sendrook-0.1.0-aarch64-apple-darwin.tar.gz")

    def test_ac13_c_windows_target_produces_zip_with_exe(self):
        out = self.out_dir()
        r = run(
            "package",
            "--target", "x86_64-pc-windows-msvc",
            "--version", "0.1.0",
            "--bin", self.fake_bin("sendrook.exe"),
            "--out", out,
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        archive = out / "sendrook-0.1.0-x86_64-pc-windows-msvc.zip"
        self.assertTrue(archive.is_file())
        self.assertFalse((out / "sendrook-0.1.0-x86_64-pc-windows-msvc.tar.gz").exists())
        self.assertEqual(Path(r.stdout.strip()).resolve(), archive.resolve())
        with zipfile.ZipFile(archive) as zf:
            self.assertEqual(set(zf.namelist()), {"sendrook.exe", "LICENSE-MIT", "LICENSE-APACHE"})
            self.assertEqual(zf.read("sendrook.exe"), self.BIN_BYTES)
        self.assert_sha_file(archive)

    def test_ac13_d_missing_bin_exits_one_and_creates_nothing(self):
        out = self.out_dir()
        r = run(
            "package",
            "--target", "aarch64-apple-darwin",
            "--version", "0.1.0",
            "--bin", "/nope/sendrook",
            "--out", out,
        )
        self.assertEqual(r.returncode, 1)
        self.assertIn("/nope/sendrook", r.stderr)
        self.assertEqual(list(out.iterdir()), [])


class Formula(Tmp):
    HASHES = {
        "aarch64-apple-darwin": "a" * 64,
        "x86_64-apple-darwin": "b" * 64,
        "x86_64-unknown-linux-gnu": "c" * 64,
    }

    def sha_dir(self, hashes=None) -> Path:
        d = self.tmp / "sha"
        d.mkdir()
        for target, digest in (hashes or self.HASHES).items():
            name = f"sendrook-0.1.0-{target}.tar.gz"
            (d / f"{name}.sha256").write_text(f"{digest}  {name}\n", encoding="utf-8")
        return d

    def out_file(self) -> Path:
        out = self.tmp / "tap" / "Formula" / "sendrook.rb"
        out.parent.mkdir(parents=True)
        return out

    def generate(self, sha_dir):
        out = self.out_file()
        r = run("formula", "--version", "0.1.0", "--sha-dir", sha_dir, "--out", out)
        return r, out

    def formula_text(self):
        r, out = self.generate(self.sha_dir())
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertTrue(out.is_file())
        return out.read_text(encoding="utf-8")

    def test_ac14_a_header_fields(self):
        text = self.formula_text()
        self.assertIn("class Sendrook < Formula", text)
        self.assertRegex(text, r'(?m)^\s*desc "[^"]+"')
        self.assertIn('homepage "https://github.com/dante241/sendrook"', text)
        # Homebrew reads the version from the release URL; `brew audit --strict` rejects a repeated `version`.
        self.assertNotIn('version "', text)
        self.assertIn("/releases/download/v0.1.0/sendrook-0.1.0-", text)
        self.assertIn('license any_of: ["MIT", "Apache-2.0"]', text)

    def test_ac14_b_url_and_sha_pairs(self):
        text = self.formula_text()
        for t in BREW_TARGETS:
            url = f'url "{URL_BASE}/v0.1.0/sendrook-0.1.0-{t}.tar.gz"'
            self.assertEqual(text.count(url), 1, t)
            # the sha256 that belongs to this url is the next one after it
            after = text[text.index(url) + len(url):]
            match = re.search(r'sha256 "([^"]*)"', after)
            self.assertIsNotNone(match, t)
            self.assertEqual(match.group(1), self.HASHES[t], t)

    def test_ac14_c_install_and_test_blocks(self):
        text = self.formula_text()
        self.assertRegex(text, r'(?s)def install\b(?:(?!\n\s*end\b).)*?bin\.install "sendrook"')
        self.assertRegex(
            text, r'(?s)test do\b(?:(?!\n\s*end\b).)*?system bin/"sendrook", "--version"'
        )

    @unittest.skipUnless(shutil.which("ruby"), "ruby not installed")
    def test_ac14_c_formula_is_valid_ruby_syntax(self):
        self.formula_text()
        out = self.tmp / "tap" / "Formula" / "sendrook.rb"
        r = subprocess.run(["ruby", "-c", str(out)], capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_ac14_d_missing_sha_file_names_target(self):
        hashes = {t: h for t, h in self.HASHES.items() if t != "x86_64-apple-darwin"}
        r, _ = self.generate(self.sha_dir(hashes))
        self.assertEqual(r.returncode, 1)
        self.assertIn("x86_64-apple-darwin", r.stderr)

    def test_ac14_d_short_hash_names_file(self):
        hashes = dict(self.HASHES, **{"x86_64-unknown-linux-gnu": "c" * 63})
        r, _ = self.generate(self.sha_dir(hashes))
        self.assertEqual(r.returncode, 1)
        self.assertIn("sendrook-0.1.0-x86_64-unknown-linux-gnu.tar.gz.sha256", r.stderr)

    def test_ac14_d_non_hex_hash_rejected(self):
        hashes = dict(self.HASHES, **{"aarch64-apple-darwin": "z" * 64})
        r, _ = self.generate(self.sha_dir(hashes))
        self.assertEqual(r.returncode, 1)
        self.assertIn("sendrook-0.1.0-aarch64-apple-darwin.tar.gz.sha256", r.stderr)


if __name__ == "__main__":
    unittest.main()
