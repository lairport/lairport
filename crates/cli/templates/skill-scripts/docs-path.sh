#!/usr/bin/env sh
# Prints where the docs for this app's version of laravel-rust-mobile are.
set -eu

host=$(rustc -vV | awk '/^host:/ { print $2 }')

meta=$(cargo metadata --format-version 1 --offline --filter-platform "$host" 2>/dev/null || cargo metadata --format-version 1 --filter-platform "$host")

printf '%s' "$meta" | python3 -c '
import json, os, sys
meta = json.load(sys.stdin)
for pkg in meta["packages"]:
    if pkg["name"] == "laravel-rust-mobile":
        print(os.path.join(os.path.dirname(pkg["manifest_path"]), "docs"))
        sys.exit(0)
sys.exit("laravel-rust-mobile package not found in cargo metadata; run `laravel-mobile init` first")
'
