"""Known advisories for one part of this repository, from RustSec and from npm's registry.

    python3 -I scripts/verify/audit.py crate       what a host gets: the crate's dependencies, and what its frontend bundles
    python3 -I scripts/verify/audit.py workspace   everything in Cargo.lock and package-lock.json, tools and tests included
    python3 -I scripts/verify/audit.py example     the example application's dependencies, Rust and npm

Run it at the repository's root, for `crate` after `npm run build`. It exits 1 when an advisory applies, and 77 when a list couldn't be fetched or
`cargo audit` isn't installed (`cargo install cargo-audit --locked`).
"""

import json
import pathlib
import re
import subprocess
import sys

part = sys.argv[1]
missing, found = [], []


def output(*command, cwd="."):
    """A command's JSON. `cargo audit` and `npm audit` exit 1 when they find something, so the exit code says nothing."""
    try:
        done = subprocess.run(command, cwd=cwd, capture_output=True, text=True)
        return json.loads(done.stdout)
    except OSError as error:
        missing.append(f"{command[0]} can't be run: {error}")
    except ValueError:
        missing.append(f"`{' '.join(command)}` gave no result: {(done.stderr.strip().splitlines() or ['it said nothing'])[-1]}")


def compiled(package):
    """The name and version of every crate a package compiles, on any platform and with any feature."""
    tree = ["cargo", "tree", "--locked", "-p", package, "--all-features", "--target", "all", "-e", "normal,build", "--prefix", "none", "--format", "{p}"]
    lines = subprocess.run(tree, capture_output=True, text=True, check=True).stdout.splitlines()
    return {tuple(line.split()[:2]) for line in lines if line}


report = output("cargo", "audit", "--json")
if report is not None:
    wanted = {"crate": "spinto", "example": "onboarding"}.get(part)
    wanted = compiled(wanted) if wanted else None
    rows = [("vulnerability", row) for row in report["vulnerabilities"]["list"]]
    rows += [(kind, row) for kind, rows_of_kind in report.get("warnings", {}).items() for row in rows_of_kind]
    for kind, row in rows:
        name, version = row["package"]["name"], row["package"]["version"]
        if wanted is None or (name, f"v{version}") in wanted:
            advisory = row.get("advisory") or {}
            print(f"{kind}: {name} {version} {advisory.get('id', '')} {advisory.get('title', '')}".strip())
            found += [name] if kind == "vulnerability" else []
    print(f"RustSec: {report['lockfile']['dependency-count']} crates in Cargo.lock, {len(wanted) if wanted else 'all'} of them looked at")

# What the crate's frontend bundles is what its notices name: the packages in app.js, and Tailwind CSS in app.css.
bundled = None
if part == "crate":
    bundled = set(re.findall(r"^## (\S+) - ", pathlib.Path("dist/THIRD-PARTY-NOTICES.md").read_text(), re.M))
    if not bundled:
        sys.exit("dist/THIRD-PARTY-NOTICES.md names no package")
command = ["npm", "audit", "--json", "--no-offline", "--registry=https://registry.npmjs.org/"]
report = output(*command, cwd="examples/onboarding" if part == "example" else ".")
if report is not None and "vulnerabilities" not in report:
    missing.append(f"`{' '.join(command)}` gave no result: {report.get('message') or report.get('error')}")
elif report is not None:
    for name, row in report["vulnerabilities"].items():
        if bundled is not None and name not in bundled:
            continue
        titles = [via["title"] for via in row["via"] if isinstance(via, dict)]
        print(f"{row['severity']}: {name} {row['range']} {'; '.join(titles)}".strip())
        found.append(name)
    print(f"npm: {report['metadata']['dependencies']['total']} packages in package-lock.json, {'all' if bundled is None else len(bundled)} of them looked at")

if found:
    print(f"{len(found)} advisories apply: {', '.join(sorted(set(found)))}")
    sys.exit(1)
if missing:
    print("; ".join(missing))
    sys.exit(77)
