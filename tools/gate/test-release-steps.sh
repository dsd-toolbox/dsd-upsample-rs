#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Runs the text of three steps of the release workflows, taken from the workflow files, with made-up input: they
# run for real only on a release tag. No network: git and the script of the block are stand-ins.
set -euo pipefail
cd "$(dirname "$0")/../.."; root=$PWD; W=$(mktemp -d); trap 'rm -rf "${W:?}"' EXIT; bad=0
step() { # WORKFLOW NAME: the step's `run: |` text, without its indent
  awk -v name="      - name: $2" '
    $0 == name { on = 1; next }
    on && /^      - / { exit }
    on && /^        run: \|$/ { text = 1; next }
    text && /^ {0,9}[^ ]/ { exit }
    text { sub(/^          /, ""); print }' "$root/.github/workflows/$1"
}
sh_like_github() { bash --noprofile --norc -eo pipefail "$1"; }
result() { if [ "$1" = "$2" ]; then echo "ok   $3"; else echo "FAIL $3: $1, want $2"; cat "$W/log"; bad=1; fi; }

# 1. release-arm.yml started by hand: which tags it takes
mkdir "$W/bin"; printf '#!/bin/sh\nexit 0\n' > "$W/bin/git"; chmod +x "$W/bin/git"
step release-arm.yml "The tag, if any, looks like a release tag" | sed 's/\${{ github.event_name }}/workflow_dispatch/g' > "$W/tag.sh"
[ -s "$W/tag.sh" ] || { echo "FAIL: no step for the tag in release-arm.yml"; exit 1; }
tag() { # TAG WANTED-STATUS
  local rc=0; TAG=$1 GITHUB_SERVER_URL=x GITHUB_REPOSITORY=y GITHUB_OUTPUT="$W/out" GITHUB_ENV="$W/env" PATH="$W/bin:$PATH" sh_like_github "$W/tag.sh" > "$W/log" 2>&1 || rc=$?
  result "$rc" "$2" "tag '$1': exit $2"; }
tag "" 0; tag v0.4.0 0; tag v0.4.0-rc1 1; tag v0.4.0-rc.1 1; tag 0.4.0 1

# 2. release.yml: the text of the job "tested", then its place in the notes of "publish"
step release.yml "Count what was tested" > "$W/count.sh"; step release.yml "Tested before release" > "$W/add.sh"
[ -s "$W/count.sh" ] && [ -s "$W/add.sh" ] || { echo "FAIL: a step of the block is not in release.yml"; exit 1; }
block() { # NAME SCRIPT-TEXT-OR-EMPTY WANTED-NOTES
  local rc=0 d=$W/$1; mkdir -p "$d/src/.github/scripts" "$d/tested"; cd "$d"; printf 'notes\n' > release-notes.md
  [ -z "$2" ] || printf '%s\n' "$2" > src/.github/scripts/tested-before-release.sh
  GITHUB_REPOSITORY=o/r GITHUB_REF_NAME=v1.2.3 NOT_COVERED=music sh_like_github "$W/count.sh" > "$W/log" 2>&1 || rc=$?
  if [ -e tested.md ]; then cp tested.md tested/; fi
  sh_like_github "$W/add.sh" >> "$W/log" 2>&1 || rc=$?
  result "$rc" 0 "$1: both steps end with 0"
  result "$(cat release-notes.md)" "$3" "$1: the notes"
  if [ "$3" = notes ]; then result "$(grep -c '^::warning::' "$W/log")" 2 "$1: both steps warn"; else result "$(grep -c '^::warning::' "$W/log" || true)" 0 "$1: no warning"; fi
  cd "$root"; }
block missing "" notes
block fails "exit 1" notes
block fails-half-way "echo '## Tested'; exit 1" notes
block silent "exit 0" notes
block prints "echo '## Tested before release'; echo \"\$*\"" "notes

## Tested before release
--plan https://github.com/o/r/blob/v1.2.3/CONTRIBUTING.md#what-no-release-job-tests --not-covered music"
# no artifact at all: the job "tested" itself failed
mkdir "$W/none"; cd "$W/none"; printf 'notes\n' > release-notes.md; rc=0; sh_like_github "$W/add.sh" > "$W/log" 2>&1 || rc=$?
result "$rc $(cat release-notes.md)" "0 notes" "no artifact: exit 0, the notes unchanged"

# 3. The macOS files that come later: the exact list of files, the line in the notes, the issue. `gh` is a stand-in.
files() { # STEP WANTED-STATUS NAME FILE...
  local rc=0 d=$W/files f; local s=$1 w=$2 n=$3; shift 3; rm -rf "$d"; mkdir "$d"
  for f in "$@"; do echo x > "$d/$f"; (cd "$d" && sha256sum "$f" > "$f.sha256"); done
  sh "$root/.github/scripts/check-release-files.sh" "$s" v1.2.3 "$d" off > "$W/log" 2>&1 || rc=1
  result "$rc" "$w" "files of $n: exit $w"; }
L=dsd-upsample-v1.2.3-x86_64-unknown-linux-gnu.tar.gz X=dsd-upsample-v1.2.3-unsigned-x86_64-pc-windows-msvc.zip M=dsd-upsample-v1.2.3-macos-universal.zip
cd "$root"; files main 0 "main" "$L" "$X"; files main 1 "main with the macOS file" "$L" "$X" "$M"; files main 1 "main without Windows" "$L"
files macos 0 "macos" "$M"; files macos 1 "macos, nothing there"; files macos 1 "macos with a Linux file" "$M" "$L"

cat > "$W/bin/gh" <<'G'
#!/bin/sh
echo "$*" >> "$GH_CALLS"
case "$1 $2" in
  "release view") cat "$GH_NOTES" ;;
  "release edit") for a; do last=$a; done; cp "$last" "$GH_NOTES" ;;
  "issue list") cat "$GH_ISSUES" ;;
esac
G
chmod +x "$W/bin/gh"; export GH_CALLS="$W/calls" GH_NOTES="$W/notes" GH_ISSUES="$W/issues"
late() { GITHUB_REF_NAME=v1.2.3 GITHUB_REPOSITORY=o/r GITHUB_SERVER_URL=https://x GITHUB_RUN_ID=7 PATH="$W/bin:$PATH" sh_like_github "$1" > "$W/log" 2>&1; }
step release.yml "Take the macOS line out of the notes" > "$W/line.sh"; step release.yml "Open or close the macOS issue" > "$W/issue.sh"
[ -s "$W/line.sh" ] && [ -s "$W/issue.sh" ] || { echo "FAIL: a macOS step is not in release.yml"; exit 1; }
mkdir "$W/late"; cd "$W/late"
arm=$'<!-- arm-follows -->\nThe Linux aarch64 files follow for this version and are added to this release.'
mac=$'<!-- macos-follows -->\nThe macOS files follow for this version and are added to this release.'
printf 'notes\n\n%s\n\n%s\n\n## Tested\n' "$arm" "$mac" > "$W/notes"; late "$W/line.sh"
result "$(cat "$W/notes")" "$(printf 'notes\n\n%s\n\n\n## Tested' "$arm")" "the macOS line goes, the ARM line and the rest stay"
late "$W/line.sh"; result "$(grep -c 'arm-follows' "$W/notes")" 1 "a second time changes nothing"
title="Release v1.2.3: macOS files are not out yet"
issue() { # RESULT OPEN-ISSUES WANTED-CALL NAME
  : > "$W/calls"; echo "$2" > "$W/issues"; DONE=$1 late "$W/issue.sh"
  result "$(grep -v '^issue list' "$W/calls" | cut -d' ' -f1-3 | tr '\n' ';')" "$3" "$4"; }
one="[{\"number\":5,\"title\":\"$title\"}]"
issue skipped "[]" "issue create --repo;" "files missing: one issue is opened"
issue cancelled "$one" "" "files missing, issue open: no second one"
issue success "$one" "issue close 5;" "files out: the issue is closed"
issue success "[]" "" "files out at once: no issue"
cd "$root"; [ "$bad" = 0 ] && echo "test-release-steps: ok"; exit "$bad"
