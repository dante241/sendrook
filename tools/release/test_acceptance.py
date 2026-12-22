"""Acceptance of the release workflow and the release tool, black-box.

The workflow `.github/workflows/release.yml` is read with PyYAML; `tools/release/release.py`
is run as a command over temporary fixtures (no network, no real binary needed).

Run: python3 -m unittest discover -s tools/release -p test_acceptance.py -v
"""

import hashlib
import json
import stat
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / ".github" / "workflows" / "release.yml"
RELEASE = ROOT / "tools" / "release" / "release.py"
REPO = "https://github.com/dante241/sendrook"
VERSION = "0.1.0"
APP_SECRETS = [
    "TAURI_SIGNING_PRIVATE_KEY",
    "TAURI_SIGNING_PRIVATE_KEY_PASSWORD",
    "APPLE_CERTIFICATE",
    "APPLE_CERTIFICATE_PASSWORD",
    "APPLE_SIGNING_IDENTITY",
    "APPLE_ID",
    "APPLE_PASSWORD",
    "APPLE_TEAM_ID",
]
CLI_TARGETS = [
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
]
BREW_TARGETS = ["aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-unknown-linux-gnu"]


def run(*args):
    return subprocess.run(
        [sys.executable, str(RELEASE), *args],
        cwd=ROOT,
        capture_output=True,
        text=True,
        timeout=120,
    )


def dump(value):
    return yaml.safe_dump(value, sort_keys=False)


def workflow():
    return yaml.safe_load(WORKFLOW.read_text())


def triggers(wf):
    # YAML 1.1 reads the bare key `on` as the boolean True.
    return wf.get("on", wf.get(True))


def needs(job):
    n = job.get("needs", [])
    return {n} if isinstance(n, str) else set(n)


def steps(job):
    return job.get("steps", [])


def matrix_rows(job):
    m = job["strategy"]["matrix"]
    if "include" in m:
        return m["include"]
    key, values = next((k, v) for k, v in m.items() if isinstance(v, list))
    return [{key: v} for v in values]


# ---------------------------------------------------------------- release workflow


class Ac12Workflow(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.wf = workflow()
        cls.jobs = cls.wf["jobs"]

    def test_ac12_b_triggers_and_permissions(self):
        on = triggers(self.wf)
        self.assertEqual(on["push"]["tags"], ["v*"])
        self.assertIn("workflow_dispatch", on)
        self.assertEqual(self.wf["permissions"]["contents"], "write")

    def test_ac12_c_app_matrix_four_rows(self):
        rows = [dump(r) for r in matrix_rows(self.jobs["app"])]
        self.assertEqual(len(rows), 4, rows)

        def has(*parts):
            return any(all(p in r for p in parts) for r in rows)

        self.assertTrue(has("macos-latest", "--target aarch64-apple-darwin"), rows)
        self.assertTrue(has("macos-latest", "--target x86_64-apple-darwin"), rows)
        self.assertTrue(has("windows-latest"), rows)
        self.assertTrue(has("ubuntu-22.04"), rows)

    def test_ac12_c_tauri_action_uploads_updater_json_as_draft(self):
        action = [s for s in steps(self.jobs["app"]) if str(s.get("uses", "")).startswith("tauri-apps/tauri-action@v1")]
        self.assertEqual(len(action), 1, steps(self.jobs["app"]))
        w = action[0].get("with", {})
        self.assertIs(w.get("uploadUpdaterJson"), True, w)
        self.assertIs(w.get("releaseDraft"), True, w)
        # The website links releases/latest/download/Sendrook_<arch>.<ext>, so asset names carry no version.
        self.assertEqual(w.get("releaseAssetNamePattern"), "[name]_[arch][ext]", w)

    def test_ac12_c_app_reads_signing_secrets(self):
        text = dump(self.jobs["app"])
        for name in APP_SECRETS:
            self.assertIn(f"secrets.{name}", text, name)

    def test_ac12_d_windows_overlay_only_when_secret_present(self):
        using = [s for s in steps(self.jobs["app"]) if "tauri.windows-sign.json" in dump(s)]
        self.assertTrue(using, "no step passes the Windows signing overlay")
        for s in using:
            cond = str(s.get("if", ""))
            self.assertIn("WINDOWS_CERTIFICATE", cond, s)
            self.assertIn("!= ''", cond.replace('"', "'"), s)

    def test_ac12_e_meta_computes_the_tag_once(self):
        meta = self.jobs["meta"]
        self.assertIn("tag", meta.get("outputs", {}), meta)
        text = dump(meta)
        self.assertIn("release.py check-tag", text)
        self.assertNotIn("GITHUB_REF_NAME", text)
        # The output tag comes from the workspace version; the pushed tag is only
        # checked against it, and only on a tag push (a manual run has none).
        step = next(s for s in meta["steps"] if s.get("id") == "tag")
        self.assertIn('tag="v$version"', step["run"])
        self.assertIn('echo "tag=$tag"', step["run"])
        self.assertNotIn("github.ref_name", step["run"])
        for value in step.get("env", {}).values():
            if "github.ref_name" in str(value):
                self.assertIn("github.ref_type == 'tag'", str(value))
        self.assertIn("meta", needs(self.jobs["app"]))
        for job in ("app", "cli"):
            self.assertIn("needs.meta.outputs.tag", dump(self.jobs[job]), job)

    def test_ac12_e_cli_after_app_for_four_targets(self):
        cli = self.jobs["cli"]
        self.assertEqual(needs(cli), {"meta", "app"})
        text = dump(cli)
        for t in CLI_TARGETS:
            self.assertIn(t, text, t)
        self.assertEqual(len(matrix_rows(cli)), 4)
        self.assertIn("tools/release/release.py package", text)
        self.assertIn("gh release upload", text)

    def test_ac12_f_homebrew_after_cli_pushes_only_with_token(self):
        brew = self.jobs["homebrew"]
        self.assertEqual(needs(brew), {"meta", "app", "cli"})
        self.assertIn("release.py formula", dump(brew))
        gated = [s for s in steps(brew) if "HOMEBREW_TAP_TOKEN" in str(s.get("if", ""))]
        self.assertTrue(gated, "no tap push step gated on HOMEBREW_TAP_TOKEN")
        whole = WORKFLOW.read_text()
        self.assertIn("${{ github.workspace }}/app/src-tauri/tauri.windows-sign.json", whole)

    def test_ac12_g_check_tag_step_is_in_meta_only(self):
        for name, job in self.jobs.items():
            if name != "meta":
                self.assertNotIn("check-tag", dump(job), name)


class Ac12CheckTag(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def fixtures(self, manifest=VERSION, package=VERSION):
        cargo = self.dir / "Cargo.toml"
        cargo.write_text(f'[workspace]\nmembers = []\n\n[workspace.package]\nversion = "{manifest}"\n')
        pkg = self.dir / "package.json"
        pkg.write_text(json.dumps({"name": "sendrook-ui", "version": package}))
        return ["--manifest", str(cargo), "--package-json", str(pkg)]

    def test_ac12_g_matching_tag_passes(self):
        r = run("check-tag", "v0.1.0", *self.fixtures())
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_ac12_h_prerelease_is_refused(self):
        r = run("check-tag", "v0.1.0-rc.1", *self.fixtures())
        self.assertEqual(r.returncode, 1)
        self.assertIn("pre-release", r.stderr)

    def test_ac12_h_other_version_names_both(self):
        r = run("check-tag", "v0.2.0", *self.fixtures())
        self.assertEqual(r.returncode, 1)
        self.assertIn("v0.2.0", r.stderr)
        self.assertIn("0.1.0", r.stderr)

    def test_ac12_h_tag_without_v_is_refused(self):
        r = run("check-tag", "0.1.0", *self.fixtures())
        self.assertEqual(r.returncode, 1, r.stderr)

    def test_ac12_h_package_json_mismatch_is_refused(self):
        r = run("check-tag", "v0.1.0", *self.fixtures(package="0.0.9"))
        self.assertEqual(r.returncode, 1)
        self.assertIn("package.json", r.stderr)


# ---------------------------------------------------------------- release package


def sha_line(path):
    return f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}"


class Ac13Package(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.out = self.dir / "out"
        self.out.mkdir()
        self.bin = self.dir / "sendrook"
        self.bin.write_bytes(b"#!/bin/sh\necho sendrook 0.1.0\n")
        self.bin.chmod(0o755)

    def tearDown(self):
        self.tmp.cleanup()

    def package(self, target, bin_path=None):
        return run(
            "package",
            "--target",
            target,
            "--version",
            VERSION,
            "--bin",
            str(bin_path or self.bin),
            "--out",
            str(self.out),
        )

    def test_ac13_a_tarball_holds_binary_and_licenses(self):
        r = self.package("aarch64-apple-darwin")
        self.assertEqual(r.returncode, 0, r.stderr)
        archive = self.out / "sendrook-0.1.0-aarch64-apple-darwin.tar.gz"
        self.assertTrue(archive.is_file(), list(self.out.iterdir()))
        with tarfile.open(archive) as tar:
            members = {m.name.lstrip("./"): m for m in tar.getmembers() if m.isfile()}
            self.assertEqual(set(members), {"sendrook", "LICENSE-MIT", "LICENSE-APACHE"})
            self.assertTrue(members["sendrook"].mode & stat.S_IXUSR, oct(members["sendrook"].mode))
            self.assertEqual(tar.extractfile(members["sendrook"]).read(), self.bin.read_bytes())

    def test_ac13_b_sha256_file_matches_the_archive(self):
        self.assertEqual(self.package("aarch64-apple-darwin").returncode, 0)
        archive = self.out / "sendrook-0.1.0-aarch64-apple-darwin.tar.gz"
        sha = self.out / "sendrook-0.1.0-aarch64-apple-darwin.tar.gz.sha256"
        lines = sha.read_text().splitlines()
        self.assertEqual(len(lines), 1, lines)
        self.assertRegex(lines[0], r"^[0-9a-f]{64}  sendrook-0\.1\.0-aarch64-apple-darwin\.tar\.gz$")
        self.assertEqual(lines[0], sha_line(archive))

    def test_ac13_c_windows_target_is_a_zip_with_exe(self):
        r = self.package("x86_64-pc-windows-msvc")
        self.assertEqual(r.returncode, 0, r.stderr)
        archive = self.out / "sendrook-0.1.0-x86_64-pc-windows-msvc.zip"
        with zipfile.ZipFile(archive) as z:
            names = {n.lstrip("./") for n in z.namelist() if not n.endswith("/")}
        self.assertEqual(names, {"sendrook.exe", "LICENSE-MIT", "LICENSE-APACHE"})
        sha = self.out / "sendrook-0.1.0-x86_64-pc-windows-msvc.zip.sha256"
        self.assertEqual(sha.read_text().splitlines(), [sha_line(archive)])

    def test_ac13_d_missing_binary_fails_naming_it(self):
        r = self.package("aarch64-apple-darwin", "/nope/sendrook")
        self.assertEqual(r.returncode, 1)
        self.assertIn("/nope/sendrook", r.stderr)
        self.assertEqual(list(self.out.iterdir()), [])


# ---------------------------------------------------------------- Homebrew formula


class Ac14Formula(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.shas = self.dir / "sha"
        self.shas.mkdir()
        self.hashes = {}
        for i, t in enumerate(BREW_TARGETS):
            h = hashlib.sha256(f"archive {i} {t}".encode()).hexdigest()
            self.hashes[t] = h
            self.write_sha(t, h)
        self.out = self.dir / "Formula" / "sendrook.rb"
        self.out.parent.mkdir()

    def tearDown(self):
        self.tmp.cleanup()

    def name(self, target):
        return f"sendrook-{VERSION}-{target}.tar.gz"

    def write_sha(self, target, h):
        (self.shas / f"{self.name(target)}.sha256").write_text(f"{h}  {self.name(target)}\n")

    def formula(self):
        return run("formula", "--version", VERSION, "--sha-dir", str(self.shas), "--out", str(self.out))

    def generated(self):
        r = self.formula()
        self.assertEqual(r.returncode, 0, r.stderr)
        return self.out.read_text()

    def test_ac14_a_header(self):
        text = self.generated()
        self.assertIn("class Sendrook < Formula", text)
        self.assertRegex(text, r'\n\s*desc "[^"]+"')
        self.assertIn(f'homepage "{REPO}"', text)
        # Homebrew reads the version from the release URL; `brew audit --strict` rejects a repeated `version`.
        self.assertNotIn('version "', text)
        self.assertIn(f"/releases/download/v{VERSION}/sendrook-{VERSION}-", text)
        self.assertIn('license any_of: ["MIT", "Apache-2.0"]', text)

    def test_ac14_b_three_url_sha_pairs(self):
        text = self.generated()
        lines = [l.strip() for l in text.splitlines()]
        for block in ("on_macos do", "on_linux do", "on_arm do", "on_intel do"):
            self.assertIn(block, lines, block)
        for t in BREW_TARGETS:
            url = f'url "{REPO}/releases/download/v{VERSION}/{self.name(t)}"'
            self.assertIn(url, lines, t)
            i = lines.index(url)
            following = next(l for l in lines[i + 1 :] if l.startswith("sha256"))
            self.assertEqual(following, f'sha256 "{self.hashes[t]}"', t)
        self.assertNotIn("windows", text)

    def test_ac14_b_targets_sit_in_their_os_and_cpu_blocks(self):
        text = self.generated()
        mac = text.index("on_macos do")
        linux = text.index("on_linux do")
        arm = text.index(self.name("aarch64-apple-darwin"))
        intel = text.index(self.name("x86_64-apple-darwin"))
        lin = text.index(self.name("x86_64-unknown-linux-gnu"))
        if mac < linux:
            self.assertTrue(mac < arm < linux and mac < intel < linux and lin > linux)
        else:
            self.assertTrue(linux < lin < mac and arm > mac and intel > mac)

    def test_ac14_c_install_and_test_blocks(self):
        text = self.generated()
        self.assertIn("def install", text)
        self.assertIn('bin.install "sendrook"', text)
        self.assertIn("test do", text)
        self.assertIn('system bin/"sendrook", "--version"', text)

    def test_ac14_d_missing_target_sha_fails_naming_it(self):
        (self.shas / f"{self.name('x86_64-apple-darwin')}.sha256").unlink()
        r = self.formula()
        self.assertEqual(r.returncode, 1)
        self.assertIn("x86_64-apple-darwin", r.stderr)

    def test_ac14_d_short_hash_fails_naming_the_file(self):
        self.write_sha("aarch64-apple-darwin", "a" * 63)
        r = self.formula()
        self.assertEqual(r.returncode, 1)
        self.assertIn(f"{self.name('aarch64-apple-darwin')}.sha256", r.stderr)


if __name__ == "__main__":
    unittest.main()
