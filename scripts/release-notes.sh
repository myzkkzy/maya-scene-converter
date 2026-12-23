#!/usr/bin/env bash
# Writes the release notes of a version to stdout, in English and Japanese
# (ADR 0032). The changes come from release-notes/<version>.{en,ja}.md; a
# prerelease (1.2.0-rc.1) uses the files of its final version (1.2.0).
#
# Usage: scripts/release-notes.sh <version> [<end commit>]
#        scripts/release-notes.sh --draft <version> [<end commit>]
#
# --draft lists the changes from the Conventional Commits on the first-parent
# history, to start release-notes/<version>.ja.md from.
#
# The changes start after the previous tag. A final version (1.2.0) ignores
# prerelease tags (1.2.0-rc.1), so that it lists everything since the last
# final version.
set -euo pipefail
cd "$(dirname "$0")/.."

draft=
if [[ $1 == --draft ]]; then draft=1; shift; fi
version=$1
end=${2:-HEAD}
repo_url=https://github.com/myzkkzy/maya-scene-converter

exclude=(--exclude "v$version")
[[ $version == *-* ]] || exclude+=(--exclude 'v*-*')
previous=$(git describe --tags --abbrev=0 --match 'v*' "${exclude[@]}" "$end" 2>/dev/null || true)

write_draft() {
  local range=${previous:+$previous..}$end
  local pattern='^([a-z]+)(\(([^)]*)\))?(!)?: (.+)$'
  local breaking='' features='' fixes='' speed='' subject body
  while IFS=$'\x1f' read -r -d $'\x1e' subject body; do
    subject=${subject#$'\n'}
    [[ $subject =~ $pattern ]] || continue
    local type=${BASH_REMATCH[1]} scope=${BASH_REMATCH[3]} bang=${BASH_REMATCH[4]} text=${BASH_REMATCH[5]}
    local line="- ${scope:+**$scope**: }$text"$'\n'
    if [[ -n $bang || $body =~ (^|$'\n')BREAKING[\ -]CHANGE: ]]; then
      breaking+=$line
      continue
    fi
    case $type in
      feat) features+=$line ;;
      fix) fixes+=$line ;;
      perf) speed+=$line ;;
    esac
  done < <(git log --first-parent --reverse --format='%s%x1f%b%x1e' "$range")
  section() { [[ -z $2 ]] || printf '## %s\n%s\n' "$1" "$2"; }
  section '互換性のない変更' "$breaking"
  section '新しい機能' "$features"
  section '修正' "$fixes"
  section '速度の改善' "$speed"
  [[ -n $breaking$features$fixes$speed ]] || printf '使い方に関わる変更はありません。\n'
}

if [[ -n $draft ]]; then
  write_draft
  exit
fi

en=release-notes/${version%%-*}.en.md
ja=release-notes/${version%%-*}.ja.md
for file in "$en" "$ja"; do
  if [[ ! -s $file ]]; then
    echo "::error::$file is missing: write the changes of $version there (docs/development-workflow.md)" >&2
    exit 1
  fi
done
count() { grep -cE "$1" "$2" || true; }
for line in '^## ' '^- '; do
  if [[ $(count "$line" "$en") != "$(count "$line" "$ja")" ]]; then
    echo "::error::$en and $ja do not list the same changes" >&2
    exit 1
  fi
done

cat "$en"
cat <<NOTES

## Usage
Extract the zip for your OS and run \`msc.exe\` in it (\`msc\` on Linux and macOS).

- Windows: \`msc-$version-windows-x64.zip\`
- Linux: \`msc-$version-linux-x64.zip\`
- macOS: \`msc-$version-macos-arm64.zip\` (Apple silicon; see the README for how to run it the first time)

See the [README]($repo_url/blob/v$version/README.md) for what \`msc\` converts, what it does not, and how to use it.

For .mb files, only what has been checked with public samples can be read. Using .ma is recommended.
NOTES
if [[ -n $previous ]]; then
  printf '\nAll changes: %s/compare/%s...v%s\n' "$repo_url" "$previous" "$version"
fi

# GitHub folds this part; a click opens it.
printf '\n<details>\n<summary><b>日本語</b></summary>\n\n'
cat "$ja"
cat <<NOTES

## 使い方
使っている OS の zip を展開し、中の \`msc.exe\`（Linux と macOS は \`msc\`）を実行します。

- Windows：\`msc-$version-windows-x64.zip\`
- Linux：\`msc-$version-linux-x64.zip\`
- macOS：\`msc-$version-macos-arm64.zip\`（Apple Silicon 用。初めて実行するときの手順は README.ja.md にあります）

できること・できないことと使い方は [README.ja.md]($repo_url/blob/v$version/README.ja.md) を見てください。

.mb は公開サンプルで確かめた範囲だけを読めます。.ma を使うことをおすすめします。

</details>
NOTES
