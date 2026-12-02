#!/bin/sh
# Copy Spinto's docs from a branch of this repository into the site.
#
#   scripts/sync-docs.sh          # from main
#   scripts/sync-docs.sh <ref>    # from another branch or commit
#
# Each page gets front matter naming its source file and commit, and its body is wrapped in
# {% raw %} so Jekyll's Liquid leaves code such as `{{` alone.
set -eu
cd "$(git rev-parse --show-toplevel)"
ref=${1:-main}
sha=$(git rev-parse "$ref^{commit}")

sync() {
  src=$1 out=$2 permalink=$3 nav_title=$4
  title=$(git show "$sha:$src" | sed -n 's/^# //p' | head -n 1)
  {
    printf -- '---\nlayout: docs\ntitle: "%s"\nnav_title: "%s"\npermalink: %s\nsource: %s\nsource_commit: %s\n---\n' \
      "$title" "$nav_title" "$permalink" "$src" "$sha"
    printf '{%% raw %%}\n'
    git show "$sha:$src" | sed '1{/^# /d;}'
    printf '\n{%% endraw %%}\n'
  } > "$out"
  echo "$out <- $src @ $(git rev-parse --short "$sha")"
}

sync docs/compatibility/laravel-rust.md docs/compatibility.md /docs/compatibility/ "Compatibility"
sync docs/architecture/reader.md docs/reader.md /docs/reader/ "How Spinto reads runs"
