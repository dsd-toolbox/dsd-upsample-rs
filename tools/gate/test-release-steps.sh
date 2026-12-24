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
cd "$root"; [ "$bad" = 0 ] && echo "test-release-steps: ok"; exit "$bad"
