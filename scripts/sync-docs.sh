#!/bin/sh
# Copy Spinto's docs from a branch of this repository into the site.
#
#   scripts/sync-docs.sh          # from main
#   scripts/sync-docs.sh <ref>    # from another branch or commit
#
# Each page gets front matter naming its source file and commit, and its body is wrapped in
# {% raw %} so Jekyll's Liquid leaves code such as `{{` alone.
#
# Links between docs, such as [Queues](queues.md#mcp-tools), are rewritten to the pages'
# URLs on the site. Every page lives at /docs/<name>/, so the link becomes ../queues/#mcp-tools.
# A relative link to any other file in the repository goes to that file on GitHub, at the
# same commit, so no link points at a page the site doesn't have.
#
# To add a page, add a line to the list below and its permalink to _data/docs.yml.
set -eu
cd "$(git rev-parse --show-toplevel)"
ref=${1:-main}
sha=$(git rev-parse "$ref^{commit}")

# source file|page in the site|permalink|title in the sidebar
PAGES='docs/quickstart.md|docs/quickstart.md|/docs/quickstart/|Quickstart
docs/installation.md|docs/installation.md|/docs/installation/|Installation
docs/deployment.md|docs/deployment.md|/docs/deployment/|Deployment
docs/compatibility/laravel-rust.md|docs/compatibility.md|/docs/compatibility/|Compatibility
docs/architecture/reader.md|docs/reader.md|/docs/reader/|The reader
docs/checks.md|docs/checks.md|/docs/checks/|Expected behaviors
docs/queues.md|docs/queues.md|/docs/queues/|Queues
docs/observations.md|docs/observations.md|/docs/observations/|Observations
docs/mcp.md|docs/mcp.md|/docs/mcp/|MCP
docs/security.md|docs/security.md|/docs/security/|Security
docs/verification/recovery.md|docs/recovery.md|/docs/recovery/|Recovery verification'
export PAGES

# Rewrite the relative links in a Markdown body. Code blocks are left alone.
rewrite_links() {
  SRC_DIR=$(dirname "$1") BLOB="https://github.com/sifrious/spinto/blob/$sha" awk '
    BEGIN {
      n = split(ENVIRON["PAGES"], lines, "\n")
      for (i = 1; i <= n; i++) { split(lines[i], f, "|"); url[f[1]] = f[3] }
    }
    function resolve(path,   parts, stack, n, depth, i, out) {
      n = split(ENVIRON["SRC_DIR"] "/" path, parts, "/")
      depth = 0
      for (i = 1; i <= n; i++) {
        if (parts[i] == "" || parts[i] == ".") continue
        if (parts[i] == "..") { if (depth > 0) depth--; continue }
        stack[++depth] = parts[i]
      }
      out = stack[1]
      for (i = 2; i <= depth; i++) out = out "/" stack[i]
      return out
    }
    function rewrite(target,   hash, path, frag, file) {
      if (target ~ /^[A-Za-z][A-Za-z0-9+.-]*:/ || target ~ /^[#\/]/) return target
      hash = index(target, "#")
      if (hash) { path = substr(target, 1, hash - 1); frag = substr(target, hash) }
      else { path = target; frag = "" }
      file = resolve(path)
      if (file in url) return "../" substr(url[file], length("/docs/") + 1) frag
      return ENVIRON["BLOB"] "/" file frag
    }
    /^[ \t]*(```|~~~)/ { fenced = !fenced; print; next }
    fenced { print; next }
    {
      line = $0; out = ""
      while (match(line, /\]\([^) ]+\)/)) {
        out = out substr(line, 1, RSTART + 1) rewrite(substr(line, RSTART + 2, RLENGTH - 3)) ")"
        line = substr(line, RSTART + RLENGTH)
      }
      print out line
    }
  '
}

sync() {
  src=$1 out=$2 permalink=$3 nav_title=$4
  title=$(git show "$sha:$src" | sed -n 's/^# //p' | head -n 1)
  {
    printf -- '---\nlayout: docs\ntitle: "%s"\nnav_title: "%s"\npermalink: %s\nsource: %s\nsource_commit: %s\n---\n' \
      "$title" "$nav_title" "$permalink" "$src" "$sha"
    printf '{%% raw %%}\n'
    git show "$sha:$src" | sed '1{/^# /d;}' | rewrite_links "$src"
    printf '\n{%% endraw %%}\n'
  } > "$out"
  echo "$out <- $src @ $(git rev-parse --short "$sha")"
}

echo "$PAGES" | while IFS='|' read -r src out permalink nav_title; do
  sync "$src" "$out" "$permalink" "$nav_title"
done

# Say which docs on that commit the site doesn't copy, so a new one isn't missed.
git ls-tree -r --name-only "$sha" -- docs | grep '\.md$' | while read -r doc; do
  echo "$PAGES" | grep -q "^$doc|" || echo "not copied: $doc (add it to PAGES in $0)" >&2
done
