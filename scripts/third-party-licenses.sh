#!/usr/bin/env bash
# Writes the licenses of the crates linked into msc to stdout. Fails when a
# crate has no license file (ADR 0026).
#
# Usage: scripts/third-party-licenses.sh <target triple>...
set -euo pipefail

sources=("${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/)

echo "msc includes the following third-party software."
echo "The licenses of the Rust standard library are in RUST-STD-LICENSES.html."

# `{p}` is "name vX.Y.Z", with a path in parentheses for msc itself.
crates=$(for target in "$@"; do
  cargo tree --color never --locked --edges normal,no-proc-macro --target "$target" \
    --prefix none --format '{p}|{l}' || exit 1
done | sed 's/ (\*)$//' | sort -u)
while IFS='|' read -r package license; do
  [[ $package != *'('* ]] || continue
  name=${package% v*} version=${package##* v}
  files=()
  for source in "${sources[@]}"; do
    dir=$source$name-$version
    [[ -d $dir ]] || continue
    while IFS= read -r file; do files+=("$file"); done < <(find "$dir" -maxdepth 1 -type f \
      \( -iname 'license*' -o -iname 'copying*' -o -iname 'copyright*' \
      -o -iname 'notice*' -o -iname 'unlicense*' \) | sort)
    break
  done
  if [[ ${#files[@]} -eq 0 ]]; then
    echo "error: no license file for $name $version" >&2
    exit 1
  fi
  printf '\n%s\n%s %s (%s)\n' \
    '================================================================' "$name" "$version" "$license"
  for file in "${files[@]}"; do
    printf '%s\n\n' "---------------- ${file##*/}"
    tr -d '\r' < "$file"
    echo
  done
done <<< "$crates"
