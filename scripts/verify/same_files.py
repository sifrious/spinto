"""Compares the files of a clone with the ones of a commit, by what's in them. `git status` goes by git's settings,
filters and lists of ignored files, and this doesn't.

    python3 -I scripts/verify/same_files.py <clone> <commit> [tracked]

With `tracked`, files that aren't the commit's may be there too, such as what a build wrote. It prints what differs, and
exits 1 when something does.
"""

import hashlib
import os
import subprocess
import sys

root, commit, only_tracked = sys.argv[1], sys.argv[2], sys.argv[3:] == ["tracked"]
listed = subprocess.run(["git", "-C", root, "ls-tree", "-rz", "--full-tree", commit], capture_output=True, check=True).stdout
wanted = {}
for line in filter(None, listed.split(b"\0")):
    about, path = line.split(b"\t", 1)
    mode, _, name = about.decode().split()
    wanted[os.fsdecode(path)] = (mode, name)


def there(path, wanted_name):
    file = os.path.join(root, path)
    if os.path.islink(file):
        mode, content = "120000", os.fsencode(os.readlink(file))
    elif os.path.isfile(file):
        mode, content = "100755" if os.access(file, os.X_OK) else "100644", open(file, "rb").read()
    else:
        return None
    kind = "sha1" if len(wanted_name) == 40 else "sha256"
    return mode, hashlib.new(kind, b"blob %d\0" % len(content) + content).hexdigest()


problems = [f"not what the commit has: {path}" for path, (mode, name) in wanted.items() if there(path, name) != (mode, name)]
if not only_tracked:
    for folder, folders, files in os.walk(root):
        if folder == root:
            folders.remove(".git")
        links = [name for name in folders if os.path.islink(os.path.join(folder, name))]
        paths = [os.path.relpath(os.path.join(folder, name), root) for name in files + links]
        problems += [f"not in the commit: {path}" for path in paths if path not in wanted]
print("\n".join(sorted(problems)) or f"{len(wanted)} files, as in the commit")
sys.exit(bool(problems))
