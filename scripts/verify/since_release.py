"""Writes down what changed between a release and a commit: every file, and every test by name.

    python3 -I scripts/verify/since_release.py <release> <commit> <file to write>

It exits 1 when a migration the release shipped isn't the same any more: an application that ran it never runs it
again. Everything else is there to be read, a test that's gone first.
"""

import re
import subprocess
import sys

release, commit, target = sys.argv[1:]
TESTS = re.compile(r"#\[(?:\w+::)*test\][\s\S]*?\bfn (\w+)|^\s*(?:it|test)(?:\.each\([\s\S]*?\))?\(\s*(['\"`])(.+?)\2", re.M)


def git(*arguments):
    return subprocess.run(["git", *arguments], capture_output=True, text=True, check=True).stdout


def tests(revision):
    files = [file for file in git("ls-tree", "-r", "--name-only", revision).splitlines() if re.search(r"\.rs$|\.(test|spec)\.tsx?$", file)]
    return {(file, rust or script) for file in files for rust, _, script in TESTS.findall(git("show", f"{revision}:{file}"))}


changed = [line.split("\t") for line in git("diff", "--no-renames", "--name-status", release, commit).splitlines()]
before, after = tests(release), tests(commit)
# A test that moved to another file is still there.
names = {name for _, name in after}
gone = sorted(test for test in before - after if test[1] not in names)
migrations = [f"{status} {file}" for status, file in changed if file.startswith("database/migrations/") and status != "A"]
lines = [f"From {release} to {commit}", ""]
lines += [f"{len(gone)} tests are gone or have another name"] + [f"  {file}: {name}" for file, name in gone] + [""]
lines += [f"{len(after - before)} tests are new"] + [f"  {file}: {name}" for file, name in sorted(after - before)] + [""]
for status, title in (("D", "removed"), ("A", "added"), ("M", "changed")):
    files = [file for kind, file in changed if kind == status]
    lines += [f"{len(files)} files {title}"] + [f"  {file}" for file in files] + [""]
open(target, "w").write("\n".join(lines))

if migrations:
    sys.exit(f"migrations that {release} shipped changed: {', '.join(migrations)}")
print(f"note: {len(before)} tests then, {len(after)} now, {len(gone)} gone or renamed; {len(changed)} files differ")
