#!/usr/bin/env python3
"""Check that every dependency this repository ships is declared in the third-party manifest.

Two rules, both from AGENTS.md:

* A dependency that goes into the deliverable has to be declared with a pinned version, its
  license and where it came from — in ``third_party/manifest.toml`` and ``third_party/LICENSES.md``.
* The version that is recorded is the version that is **resolved**, not the range written in
  ``package.json``: a range is not a pin, and the range and the lock file disagreeing is exactly
  the case a manifest cannot record.

Only **direct** runtime dependencies are checked. Build tools (``devDependencies``) do not ship, so
they do not belong in the license list — the same rule the editor's crate list follows. Transitive
packages keep the license their own package declares and are not listed here one by one.

The two Node projects are the ones this repository owns now. The editor lives in its own
repository (WorkEdit) and keeps its own crate list, so the Rust entries still in this manifest are
not checked here: they are not this repository's dependencies.

Usage:
    python scripts/check-third-party.py           # check
    python scripts/check-third-party.py --write   # add the missing entries, then check
"""

from __future__ import annotations

import argparse
import json
import sys
import tomllib
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
MANIFEST_PATH = REPO_ROOT / "third_party" / "manifest.toml"
NODE_PROJECTS = ("codeweaver-hermes-lab", "codeweaver-workspace")
NPM_SOURCE_PREFIX = "https://registry.npmjs.org/"


def read_json(path: Path) -> dict:
    with path.open(encoding="utf-8") as handle:
        return json.load(handle)


def resolved_versions(project: str) -> dict[str, str]:
    """The version each dependency is pinned to by the lock file."""
    lock = read_json(REPO_ROOT / project / "package-lock.json")
    packages = lock.get("packages", {})
    versions: dict[str, str] = {}
    for name in read_json(REPO_ROOT / project / "package.json").get("dependencies", {}):
        entry = packages.get(f"node_modules/{name}")
        if not entry or "version" not in entry:
            raise SystemExit(
                f"{project}: '{name}' is not in package-lock.json; run 'npm install' and commit the lock file"
            )
        versions[name] = entry["version"]
    return versions


def license_of(project: str, name: str) -> str:
    """The license the installed package declares for itself."""
    path = REPO_ROOT / project / "node_modules" / name / "package.json"
    if not path.exists():
        return ""
    value = read_json(path).get("license")
    if isinstance(value, str):
        return value
    if isinstance(value, dict) and isinstance(value.get("type"), str):
        return value["type"]
    return ""


def npm_source(name: str, version: str) -> str:
    # The tarball of a scoped package keeps the scope in the path.
    file_name = name.split("/")[-1]
    return f"{NPM_SOURCE_PREFIX}{name}/-/{file_name}-{version}.tgz"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--write",
        action="store_true",
        help="append the missing entries to the manifest (the license is read from node_modules)",
    )
    args = parser.parse_args()

    declared: dict[str, dict] = {}
    if MANIFEST_PATH.exists():
        with MANIFEST_PATH.open("rb") as handle:
            document = tomllib.load(handle)
        for entry in document.get("dependency", []):
            name = entry.get("name")
            if isinstance(name, str):
                declared[name] = entry
    else:
        document = {"dependency": []}

    wanted: dict[str, dict] = {}
    for project in NODE_PROJECTS:
        for name, version in resolved_versions(project).items():
            wanted[name] = {"version": version, "project": project}

    missing = [name for name in wanted if name not in declared]
    wrong_version = [
        name
        for name in wanted
        if name in declared and declared[name].get("version") != wanted[name]["version"]
    ]
    # An npm entry that is no longer a dependency is a stale entry: the manifest has to say what
    # the deliverable actually contains.
    stale = [
        name
        for name, entry in declared.items()
        if name not in wanted and str(entry.get("source", "")).startswith(NPM_SOURCE_PREFIX)
    ]

    if args.write and missing:
        lines: list[str] = []
        for name in sorted(missing):
            version = wanted[name]["version"]
            license_text = license_of(wanted[name]["project"], name) or "UNKNOWN"
            lines.append(
                "\n[[dependency]]\n"
                f'name = "{name}"\n'
                f'version = "{version}"\n'
                f'license = "{license_text}"\n'
                f'source = "{npm_source(name, version)}"'
            )
        with MANIFEST_PATH.open("a", encoding="utf-8") as handle:
            handle.write("\n".join(lines) + "\n")
        print(f"added {len(missing)} entries to {MANIFEST_PATH.relative_to(REPO_ROOT)}")
        # The manifest is read again: what is reported below is what the file now says, not what it
        # said before the write.
        with MANIFEST_PATH.open("rb") as handle:
            document = tomllib.load(handle)
        declared = {
            entry["name"]: entry
            for entry in document.get("dependency", [])
            if isinstance(entry.get("name"), str)
        }
        missing = [name for name in wanted if name not in declared]
        wrong_version = [
            name
            for name in wanted
            if name in declared and declared[name].get("version") != wanted[name]["version"]
        ]
        stale = [
            name
            for name, entry in declared.items()
            if name not in wanted and str(entry.get("source", "")).startswith(NPM_SOURCE_PREFIX)
        ]

    problems = 0
    for name in sorted(missing):
        print(f"MISSING  {name}@{wanted[name]['version']} is not declared in the third-party manifest")
        problems += 1
    for name in sorted(wrong_version):
        print(
            f"VERSION  {name} is declared as {declared[name].get('version')} but the lock file resolves "
            f"{wanted[name]['version']}"
        )
        problems += 1
    for name in sorted(stale):
        print(f"STALE    {name} is declared but no project depends on it any more")
        problems += 1

    if problems:
        print(f"\n{problems} problem(s). Run with --write to add the missing entries.", file=sys.stderr)
        return 1

    print(f"ok: {len(wanted)} runtime dependencies are declared with their resolved versions")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
