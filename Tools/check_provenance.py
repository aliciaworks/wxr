"""The licensing records and the content they govern, checked to agree.

Three records claim what the third-party content in this repository is: `crates/wxr-webxr/webidl/LICENSE.md`
for the WebXR IDL and the Rust generated from it, `patches/README.md` for the wgpu diffs, and
`THIRD-PARTY-LICENSES.md` for the whole. A claim in one of them that the content no longer matches is a
license notice that is wrong in the file a recipient reads, which is the one place it must not be.

What is checked is what can be checked mechanically: the IDL files and the generator's own pins agree on
which files exist, whether each is a verbatim webref snapshot or an extraction with its repository and
commit, and that every generated binding carries the attribution the license requires. `webidl/LICENSE.md`
has to carry the W3C license text, the change notice with the same sources the snapshots name, and every
file's name. The patch files, `Tools/patch-deps.sh`'s fetch list and `patches/README.md` have to name the
same crates at the same base versions, and the record files each name have to exist.

Exit 1 when a record and the content disagree, 0 when they line up.
"""

from __future__ import annotations

import importlib.util
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WEBIDL = ROOT / "crates" / "wxr-webxr" / "webidl"
ENABLED = WEBIDL / "enabled"
SYS = ROOT / "crates" / "wxr-webxr" / "src" / "sys"
LICENSE = WEBIDL / "LICENSE.md"
PATCHES = ROOT / "patches"
THIRD_PARTY = ROOT / "THIRD-PARTY-LICENSES.md"


def refresh_module():
    """The generator module, whose pins are the source of truth for the IDL file list."""
    path = ROOT / "Tools" / "refresh_webxr_idl.py"
    spec = importlib.util.spec_from_file_location("refresh_webxr_idl", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def check_webidl(license_text: str, problems: list[str]) -> None:
    """The IDL directory against the generator's pins and the license record."""
    refresh = refresh_module()
    expected = {
        *(f"{spec}.webidl" for spec in refresh.SPECS),
        *(f"{name}.webidl" for name, _, _ in refresh.EXTRAS),
        "externs.webidl",
    }
    actual = {path.name for path in ENABLED.glob("*.webidl")}
    for missing in sorted(expected - actual):
        problems.append(f"webidl: `enabled/{missing}` is pinned by the generator but missing")
    for extra in sorted(actual - expected):
        problems.append(f"webidl: `enabled/{extra}` is not pinned by the generator")

    notice_uris = set(re.findall(r"^- .+ \((https?://[^)]+)\)$", license_text, re.M))
    for spec in refresh.SPECS:
        path = ENABLED / f"{spec}.webidl"
        if not path.is_file():
            continue
        lines = path.read_text(encoding="utf-8").splitlines()
        header = "\n".join(lines[:4])
        if not header.startswith(
            "// GENERATED CONTENT - DO NOT EDIT\n"
            "// Content was automatically extracted by Reffy into webref\n"
            "// (https://github.com/w3c/webref)\n"
        ):
            problems.append(f"webidl: `enabled/{spec}.webidl` does not carry the webref extraction header")
        else:
            match = re.match(r"^// Source: (.+) \((https?://[^)]+)\)$", lines[3] if len(lines) > 3 else "")
            if not match:
                problems.append(f"webidl: `enabled/{spec}.webidl`'s Source line names no title and URL")
            elif match.group(2) not in notice_uris:
                problems.append(
                    f"webidl: `enabled/{spec}.webidl` comes from {match.group(2)}, which the notice of "
                    "changes in `webidl/LICENSE.md` does not list"
                )
        if f"`{spec}`" not in license_text:
            problems.append(f"webidl: `webidl/LICENSE.md` does not name `{spec}`")

    for name, repository, commit in refresh.EXTRAS:
        path = ENABLED / f"{name}.webidl"
        if not path.is_file():
            continue
        expected_header = refresh.EXTRAS_HEADER.format(repository=repository, commit=commit)
        if not path.read_text(encoding="utf-8").startswith(expected_header):
            problems.append(
                f"webidl: `enabled/{name}.webidl` does not carry the extraction header for "
                f"{repository} at {commit}"
            )
        if f"`{name}`" not in license_text:
            problems.append(f"webidl: `webidl/LICENSE.md` does not name `{name}`")

    externs = ENABLED / "externs.webidl"
    if externs.is_file():
        text = externs.read_text(encoding="utf-8")
        if "Ours, not W3C's" not in text or "workspace's MIT license" not in text:
            problems.append("webidl: `enabled/externs.webidl` does not say it is ours under MIT")

    # The license text and change notice W3C's terms require. The phrases are the actual clauses, not a
    # paraphrase: if the text is replaced wholesale, these are what say the replacement is the same grant.
    for phrase in (
        "W3C Software and Document License",
        "Permission to copy, modify, and distribute this work",
        "THIS WORK IS PROVIDED \"AS IS,\"",
        "COPYRIGHT HOLDERS WILL NOT BE LIABLE",
        "Notice of changes",
        "Copyright (C) W3C (MIT, ERCIM, Keio, Beihang)",
    ):
        if phrase not in license_text:
            problems.append(f"webidl: `webidl/LICENSE.md` is missing the license text/notice phrase `{phrase}`")

    notice_lines = [line for line in license_text.splitlines() if line.startswith("- ")]
    if len(notice_lines) != len(refresh.SPECS) + len(refresh.EXTRAS):
        problems.append(
            f"webidl: `webidl/LICENSE.md` lists {len(notice_lines)} specifications in its notice, "
            f"expected {len(refresh.SPECS) + len(refresh.EXTRAS)}"
        )

    # Every generated binding must begin with the attribution header the generator writes. Checking the
    # first bytes catches a regeneration that skipped the header pass, or a hand edit that replaced it.
    if not SYS.is_dir():
        problems.append("webidl: `crates/wxr-webxr/src/sys/` is missing")
        return
    bindings = sorted(SYS.glob("gen_*.rs"))
    if not bindings:
        problems.append("webidl: `crates/wxr-webxr/src/sys/` contains no generated bindings")
    for path in bindings:
        if not path.read_text(encoding="utf-8").startswith(refresh.GEN_HEADER):
            problems.append(f"webidl: `{path.relative_to(ROOT)}` does not begin with the attribution header")
    module = SYS / "mod.rs"
    if not module.is_file() or not module.read_text(encoding="utf-8").startswith(refresh.BANNER):
        problems.append("webidl: `crates/wxr-webxr/src/sys/mod.rs` does not begin with the generator banner")


def check_patches(problems: list[str]) -> None:
    """The patch files, the fetch list and the licensing record against each other."""
    patch_stems = {path.stem for path in PATCHES.glob("*.patch")}
    script = (ROOT / "Tools" / "patch-deps.sh").read_text(encoding="utf-8")
    fetched = dict(
        (name, version)
        for name, version in re.findall(r"^fetch\s+(\S+)\s+(\S+)\s*$", script, re.M)
    )
    readme = (PATCHES / "README.md").read_text(encoding="utf-8")
    documented = dict(
        (name, version)
        for name, version in re.findall(r"^- \*\*`([^`]+)`\*\* \(base ([^)]+)\)", readme, re.M)
    )
    third_party = THIRD_PARTY.read_text(encoding="utf-8")

    for stem in sorted(patch_stems - set(fetched)):
        problems.append(f"patches: `patches/{stem}.patch` is not fetched by `Tools/patch-deps.sh`")
    for name in sorted(set(fetched) - patch_stems):
        problems.append(f"patches: `Tools/patch-deps.sh` fetches `{name}`, which has no patch file")
    for name in sorted(set(fetched) - set(documented)):
        problems.append(f"patches: `patches/README.md` does not document `{name}`")
    for name in sorted(set(documented) - set(fetched)):
        problems.append(f"patches: `patches/README.md` documents `{name}`, which `Tools/patch-deps.sh` does not fetch")
    for name in sorted(set(fetched) & set(documented)):
        if fetched[name] != documented[name]:
            problems.append(
                f"patches: `{name}` is base {fetched[name]} in `Tools/patch-deps.sh` and "
                f"base {documented[name]} in `patches/README.md`"
            )

    if "THIRD-PARTY-LICENSES.md" not in readme:
        problems.append("patches: `patches/README.md` does not point at `THIRD-PARTY-LICENSES.md`")
    if "MIT OR Apache-2.0" not in readme:
        problems.append("patches: `patches/README.md` does not state the upstream license")
    for name in sorted(set(fetched)):
        if f"`{name}`" not in third_party:
            problems.append(f"provenance: `THIRD-PARTY-LICENSES.md` does not name `{name}`")
    for version in sorted(set(fetched.values())):
        if f"(base {version})" not in third_party:
            problems.append(f"provenance: `THIRD-PARTY-LICENSES.md` does not record base {version}")


def check_third_party(problems: list[str]) -> None:
    """The root record's references to the files that carry the actual terms."""
    text = THIRD_PARTY.read_text(encoding="utf-8")
    flat = " ".join(text.split())
    for phrase in (
        "W3C Software and Document License",
        "MIT OR Apache-2.0",
        "patches/README.md",
    ):
        if phrase not in flat:
            problems.append(f"provenance: `THIRD-PARTY-LICENSES.md` does not mention `{phrase}`")

    # Local links in the record have to resolve; a moved license file would otherwise leave the record
    # pointing a recipient at nothing.
    for target in re.findall(r"\[[^\]]+\]\(([^)]+)\)", text):
        if "://" in target or target.startswith("#"):
            continue
        if not (ROOT / target).exists():
            problems.append(f"provenance: `THIRD-PARTY-LICENSES.md` links to missing `{target}`")

    license_text = LICENSE.read_text(encoding="utf-8")
    for name in ("webidl/LICENSE.md", "vendor/objc2/LICENSE.md"):
        if name not in text:
            problems.append(f"provenance: `THIRD-PARTY-LICENSES.md` does not point at `{name}`")
    if "ships with the published crate" not in " ".join(license_text.split()):
        problems.append("webidl: `webidl/LICENSE.md` does not say it ships with the published crate")


def main() -> int:
    problems: list[str] = []
    license_text = LICENSE.read_text(encoding="utf-8") if LICENSE.is_file() else ""
    if not license_text:
        problems.append("webidl: `crates/wxr-webxr/webidl/LICENSE.md` is missing")
    if not THIRD_PARTY.is_file():
        problems.append("provenance: `THIRD-PARTY-LICENSES.md` is missing")
        text = ""
    else:
        text = THIRD_PARTY.read_text(encoding="utf-8")
    if text:
        check_webidl(license_text, problems)
        check_patches(problems)
        check_third_party(problems)

    if not problems:
        print("the provenance headers, the license record and the patch list agree")
        return 0
    for problem in problems:
        print(f"  {problem}")
    print(f"\n{len(problems)} provenance problem(s)")
    return 1


if __name__ == "__main__":
    sys.exit(main())
