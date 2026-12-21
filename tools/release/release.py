#!/usr/bin/env python3
"""Release helper for sendrook (python3 stdlib only).

  release.py check-tag <TAG> [--manifest Cargo.toml] [--package-json app/ui/package.json]
  release.py package --target <TRIPLE> --version <V> --bin <PATH> --out <DIR>
  release.py formula --version <V> --sha-dir <DIR> --out <FILE> [--repo dante241/sendrook]
"""

import argparse
import hashlib
import json
import re
import sys
import tarfile
import tomllib
import zipfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
LICENSES = ("LICENSE-MIT", "LICENSE-APACHE")
BREW_TARGETS = ("aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-unknown-linux-gnu")
SHA_RE = re.compile(r"^[0-9a-f]{64}$")


class ReleaseError(Exception):
    pass


def check_tag(tag: str, manifest: Path, package_json: Path) -> None:
    version = tomllib.loads(manifest.read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    if "-" in tag or "-" in version:
        raise ReleaseError(
            f"pre-release tag {tag} / version {version} is not allowed (msi rejects pre-release versions)"
        )
    if tag != f"v{version}":
        raise ReleaseError(f"tag {tag} does not match workspace version {version} (expected v{version})")
    ui_version = json.loads(package_json.read_text(encoding="utf-8")).get("version")
    if ui_version != version:
        raise ReleaseError(
            f"package.json version {ui_version} ({package_json}) differs from workspace version {version}"
        )


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def package(target: str, version: str, bin_path: Path, out_dir: Path) -> Path:
    if not bin_path.is_file():
        raise ReleaseError(f"binary not found: {bin_path}")
    out_dir.mkdir(parents=True, exist_ok=True)
    stem = f"sendrook-{version}-{target}"
    if "windows" in target:
        archive = out_dir / f"{stem}.zip"
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as zf:
            exe = zipfile.ZipInfo("sendrook.exe")
            exe.external_attr = (0o100755 << 16)
            exe.compress_type = zipfile.ZIP_DEFLATED
            zf.writestr(exe, bin_path.read_bytes())
            for lic in LICENSES:
                zf.write(REPO_ROOT / lic, lic)
    else:
        archive = out_dir / f"{stem}.tar.gz"

        def normalize(mode):
            def apply(info: tarfile.TarInfo) -> tarfile.TarInfo:
                info.mode = mode
                info.uid = info.gid = 0
                info.uname = info.gname = ""
                return info
            return apply

        with tarfile.open(archive, "w:gz") as tar:
            tar.add(bin_path, arcname="sendrook", filter=normalize(0o755))
            for lic in LICENSES:
                tar.add(REPO_ROOT / lic, arcname=lic, filter=normalize(0o644))
    archive.with_name(archive.name + ".sha256").write_text(
        f"{sha256_file(archive)}  {archive.name}\n", encoding="utf-8"
    )
    return archive


FORMULA = """\
class Sendrook < Formula
  desc "Local-first API client for HTTP, gRPC, WebSocket and more"
  homepage "https://github.com/{repo}"
  version "{version}"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "{url[aarch64-apple-darwin]}"
      sha256 "{sha[aarch64-apple-darwin]}"
    end
    on_intel do
      url "{url[x86_64-apple-darwin]}"
      sha256 "{sha[x86_64-apple-darwin]}"
    end
  end

  on_linux do
    on_intel do
      url "{url[x86_64-unknown-linux-gnu]}"
      sha256 "{sha[x86_64-unknown-linux-gnu]}"
    end
  end

  def install
    bin.install "sendrook"
  end

  test do
    system bin/"sendrook", "--version"
  end
end
"""


def formula(version: str, sha_dir: Path, out: Path, repo: str) -> None:
    urls, shas = {}, {}
    for target in BREW_TARGETS:
        name = f"sendrook-{version}-{target}.tar.gz"
        sha_file = sha_dir / f"{name}.sha256"
        if not sha_file.is_file():
            raise ReleaseError(f"missing sha256 file for target {target}: {sha_file}")
        fields = sha_file.read_text(encoding="utf-8").split()
        digest = fields[0].lower() if fields else ""
        if not SHA_RE.match(digest):
            raise ReleaseError(f"{sha_file}: not a 64-hex sha256 hash: {digest!r}")
        urls[target] = f"https://github.com/{repo}/releases/download/v{version}/{name}"
        shas[target] = digest
    out.write_text(FORMULA.format(repo=repo, version=version, url=urls, sha=shas), encoding="utf-8")


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(prog="release.py", description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)

    p = sub.add_parser("check-tag", help="verify a release tag matches the workspace version")
    p.add_argument("tag")
    p.add_argument("--manifest", type=Path, default=REPO_ROOT / "Cargo.toml")
    p.add_argument("--package-json", type=Path, default=REPO_ROOT / "app" / "ui" / "package.json")

    p = sub.add_parser("package", help="archive a CLI binary with licenses and a .sha256")
    p.add_argument("--target", required=True)
    p.add_argument("--version", required=True)
    p.add_argument("--bin", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)

    p = sub.add_parser("formula", help="write the Homebrew formula from release .sha256 files")
    p.add_argument("--version", required=True)
    p.add_argument("--sha-dir", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--repo", default="dante241/sendrook")

    args = parser.parse_args(argv)
    try:
        if args.command == "check-tag":
            check_tag(args.tag, args.manifest, args.package_json)
        elif args.command == "package":
            print(package(args.target, args.version, args.bin, args.out))
        else:
            formula(args.version, args.sha_dir, args.out, args.repo)
    except ReleaseError as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
