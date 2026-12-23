#!/usr/bin/env bash
# Writes the release notes of a version to stdout, from the Conventional
# Commits on the first-parent history (ADR 0026).
#
# Usage: scripts/release-notes.sh <version> [<end commit>]
#
# The notes start after the previous tag. A final version (1.2.0) ignores
# prerelease tags (1.2.0-rc.1), so that it lists everything since the last
# final version.
set -euo pipefail

version=$1
end=${2:-HEAD}
repo_url=https://github.com/myzkkzy/maya-scene-converter

exclude=(--exclude "v$version")
[[ $version == *-* ]] || exclude+=(--exclude 'v*-*')
previous=$(git describe --tags --abbrev=0 --match 'v*' "${exclude[@]}" "$end" 2>/dev/null || true)
range=${previous:+$previous..}$end

pattern='^([a-z]+)(\(([^)]*)\))?(!)?: (.+)$'
breaking='' features='' fixes='' speed=''
while IFS=$'\x1f' read -r -d $'\x1e' subject body; do
  subject=${subject#$'\n'}
  [[ $subject =~ $pattern ]] || continue
  type=${BASH_REMATCH[1]} scope=${BASH_REMATCH[3]} bang=${BASH_REMATCH[4]} text=${BASH_REMATCH[5]}
  line="- ${scope:+**$scope**: }$text"$'\n'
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
[[ -n $breaking$features$fixes$speed ]] || printf '使い方に関わる変更はありません。\n\n'

cat <<NOTES
## 使い方
使っている OS の zip を展開し、中の \`msc.exe\`（Linux と macOS は \`msc\`）を実行します。

- Windows：\`msc-$version-x86_64-pc-windows-msvc.zip\`
- Linux：\`msc-$version-x86_64-unknown-linux-musl.zip\`
- macOS：\`msc-$version-aarch64-apple-darwin.zip\`（Apple Silicon 用。初めて実行するときの手順は README.ja.md にあります）

できること・できないことと使い方は [README]($repo_url/blob/v$version/README.ja.md) を見てください。

.mb は公開サンプルで確かめた範囲だけを読めます。.ma を使うことをおすすめします。
NOTES
if [[ -n $previous ]]; then
  printf '\nすべての変更：%s/compare/%s...v%s\n' "$repo_url" "$previous" "$version"
fi
