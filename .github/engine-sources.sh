#!/bin/sh
# One SHA-256 for everything that the engine is built from.
#
# `Artifacts.toml` carries it beside the addresses of the engines, and the R package offers a download only
# where it is the same. A version is not enough to tell: the number stays as it is from one release to the
# next while the sources move on, so a package would bring an engine older than itself and say nothing.
set -e
cd "$(dirname "$0")/.."
if command -v sha256sum >/dev/null 2>&1; then hash="sha256sum"; else hash="shasum -a 256"; fi
find Cargo.toml Cargo.lock god-core/Cargo.toml god-core/src god-cli/Cargo.toml god-cli/src -type f \
     \( -name '*.rs' -o -name 'Cargo.*' \) | LC_ALL=C sort |
  while read -r file; do echo "$file"; cat "$file"; done | $hash | cut -d' ' -f1
