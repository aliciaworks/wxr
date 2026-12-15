#!/usr/bin/env python3
"""Vendor the objc2 packages wxr uses, from a local fork checkout.

The fork's remote is gone, so refreshing its generated ARKit bindings is a local operation: give this a
checkout that already contains the generation output and it replaces vendor/objc2 with the source closure
Cargo needs. Nothing is cloned, downloaded, committed or pushed.

Usage: python3 Tools/vendor_objc2.py <fork-checkout> [destination]

The optional destination exists so a refresh can be compared before it replaces vendor/objc2.
"""

import json
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VENDOR = Path("vendor/objc2")
# The symlinks in the fork point at these directories from inside a package. They are copied as real files
# and directories in the vendored tree, which is what makes that tree self-contained.
SUPPORT = (Path("docs"), Path("examples/app"), Path("generated/Dispatch"))


def direct_packages() -> list[Path]:
    """The package directories named by wxr's patch table, relative to the objc2 workspace."""
    manifest = tomllib.loads((ROOT / "Cargo.toml").read_text())
    paths = []
    for entry in manifest["patch"]["crates-io"].values():
        path = entry.get("path", "")
        if path.startswith(f"{VENDOR}/"):
            paths.append(Path(path).relative_to(VENDOR))
    if not paths:
        raise SystemExit(f"no objc2 packages under {VENDOR} in the root Cargo.toml")
    return sorted(set(paths))


def copy_tree(source: Path, destination: Path, *, preserve_links: bool = False) -> None:
    if not source.is_dir():
        raise SystemExit(f"expected a directory: {source}")
    destination.parent.mkdir(parents=True, exist_ok=True)
    # Metadata is read with links preserved, so a link to generated/ still resolves inside the fork. The
    # final copy dereferences it: a package in vendor must never depend on the checkout it came from.
    shutil.copytree(source, destination, symlinks=preserve_links)


def workspace_manifest(source: Path, packages: list[Path]) -> str:
    """Keep upstream's workspace fields, but only ask Cargo to load the packages wxr names.

    The fork also contains test crates that refer to frameworks absent from a Cargo-generated checkout.
    They are not dependencies of wxr and must not be workspace members in the staging tree.
    """
    text = (source / "Cargo.toml").read_text()
    members = 'members = [\n' + ''.join(f'    "{package}",\n' for package in packages) + "]"
    text, count = re.subn(r"(?ms)^members = \[.*?^\]", members, text, count=1)
    if count != 1:
        raise SystemExit("the objc2 workspace manifest has no members table to narrow")
    return text


def closure(work: Path) -> list[dict]:
    result = subprocess.run(
        ["cargo", "metadata", "--offline", "--no-deps", "--format-version", "1"],
        cwd=work,
        check=True,
        capture_output=True,
        text=True,
    )
    return json.loads(result.stdout)["packages"]


def vendor(fork: Path, destination: Path) -> None:
    packages = direct_packages()
    staging = Path(tempfile.mkdtemp(prefix=".objc2-stage-", dir=destination.parent))
    work = Path(tempfile.mkdtemp(prefix="objc2-work-"))
    try:
        for directory in (Path("crates"), Path("framework-crates"), *SUPPORT):
            copy_tree(fork / directory, work / directory, preserve_links=True)
        (work / "Cargo.toml").write_text(workspace_manifest(fork, packages))
        for licence in fork.glob("LICENSE*"):
            shutil.copy2(licence, work / licence.name)

        resolved = closure(work)
        for package in resolved:
            source = Path(package["manifest_path"]).parent.resolve()
            relative = source.relative_to(work.resolve())
            copy_tree(source, staging / relative)

        (staging / "Cargo.toml").write_text(workspace_manifest(fork, packages))
        for relative in SUPPORT:
            copy_tree(work / relative, staging / relative)
        for licence in work.glob("LICENSE*"):
            shutil.copy2(licence, staging / licence.name)

        links = [path for path in staging.rglob("*") if path.is_symlink()]
        if links:
            raise SystemExit(f"a vendored symlink would escape the tree: {links[0]}")
        if destination.exists():
            shutil.rmtree(destination)
        shutil.move(staging, destination)
        print(f"vendored {len(resolved)} packages into {destination}")
    finally:
        shutil.rmtree(work, ignore_errors=True)
        if staging.exists():
            shutil.rmtree(staging)


def main() -> int:
    if len(sys.argv) not in (2, 3):
        raise SystemExit(__doc__)
    fork = Path(sys.argv[1]).resolve()
    destination = Path(sys.argv[2]).resolve() if len(sys.argv) == 3 else ROOT / VENDOR
    if not (fork / "Cargo.toml").is_file():
        raise SystemExit(f"not an objc2 workspace: {fork}")
    destination.parent.mkdir(parents=True, exist_ok=True)
    vendor(fork, destination)
    revision = subprocess.run(
        ["git", "-C", str(fork), "rev-parse", "HEAD"],
        capture_output=True,
        text=True,
    )
    if revision.returncode == 0:
        print(f"record revision {revision.stdout.strip()} in vendor/README.md and Cargo.toml")
    print(f"compare with: diff -qr {ROOT / VENDOR} {destination}")
    return 0


if __name__ == "__main__":
    sys.exit(main())