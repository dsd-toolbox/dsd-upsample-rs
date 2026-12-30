#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Tests tools/gate/fuzz.sh with stand-ins for cargo and the fuzz targets: which inputs each stage reads, the table of
# the code reached, and that a warning never turns into a failure nor a failure into a pass.
# Usage: tools/gate/test-fuzz.sh   (no fuzzer needed; ends in a few seconds)
set -euo pipefail
cd "$(dirname "$0")/../.."; W=$(mktemp -d); trap 'rm -rf "${W:?}"' EXIT; bad=0
export GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@localhost GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@localhost
has() { if grep -qE -- "$2" "$1"; then echo "ok   $3"; else echo "FAIL $3: no '$2' in:"; cat "$1"; bad=1; fi; }
hasnot() { if grep -qE -- "$2" "$1"; then echo "FAIL $3: '$2' in:"; cat "$1"; bad=1; else echo "ok   $3"; fi; }

# a product with two targets, and an origin with saved inputs for one of them
R=$W/r; B=$R/fuzz/target/x86_64-unknown-linux-gnu/release; mkdir -p "$W/bin" "$R/tools/gate" "$B" "$W/s/corpus/capi"
cp tools/gate/fuzz.sh "$R/tools/gate/"
printf '# c\nv1 capi 10 900\nv2 capi 20 500\n' > "$R/tools/gate/fuzz-coverage.txt"
printf '#!/bin/sh\n[ "$2" != list ] || printf "capi\\nstream\\n"\n' > "$W/bin/cargo"
cat > "$B/capi" <<'T'
#!/bin/sh
echo "args: $*"; echo x > "$1/found"
echo "#2 INITED cov: 7 ft: 9 corp: 1/1b"; echo "#33 DONE   cov: ${COV:-600} ft: 1200 corp: 4/9b"
echo "stat::number_of_executed_units: 33"; exit "${RC:-0}"
T
cp "$B/capi" "$B/stream"; chmod +x "$W/bin/cargo" "$B"/*
git init -q -b deep-corpus "$W/s"; echo a > "$W/s/corpus/capi/a"; git -C "$W/s" add -A; git -C "$W/s" commit -q -m c
git init -q -b main "$R"; git -C "$R" remote add origin "$W/s"
run() { # WANTED-STATUS NAME [VAR=VALUE]...
  local rc=0 w=$1 n=$2; shift 2
  env PATH="$W/bin:$PATH" GATE_OUT="$W/out" FUZZ_SECONDS=1 "$@" sh "$R/tools/gate/fuzz.sh" > "$W/log" 2>&1 || rc=$?
  if [ "$rc" = "$w" ]; then echo "ok   $n: exit $w"; else echo "FAIL $n: exit $rc, want $w"; cat "$W/log"; bad=1; fi; }

run 0 "first stage"
hasnot "$W/out/fuzz/capi.log" saved-inputs "first stage: no saved inputs"
has "$W/log" '^capi 33 600 - - -$' "first stage: nothing to compare with"
run 0 "second stage"
has "$W/out/fuzz/capi.log" '^args: corpus/capi target/saved-inputs/capi ' "second stage: the saved inputs, after corpus/"
hasnot "$W/out/fuzz/stream.log" saved-inputs "second stage: a target without saved inputs"
has "$W/log" 'with 1 saved inputs of deep-corpus [0-9a-f]{40}$' "second stage: which inputs"
has "$W/out/fuzz/coverage.txt" '^capi 33 600 v2 20 500$' "second stage: beside the last release"
hasnot "$W/log" '::warning::' "second stage: no warning"
run 0 "less code reached" COV=499
has "$W/log" '^::warning::fuzz: capi reached less code than in v2: 499, then 500' "less code reached: a warning"
run 1 "a target fails" RC=77
git -C "$R" remote set-url origin "$W/none"
run 0 "no branch deep-corpus"
has "$W/log" '^::warning::fuzz: second stage without saved inputs' "no branch deep-corpus: a warning"
hasnot "$W/out/fuzz/capi.log" saved-inputs "no branch deep-corpus: runs as before"
[ "$bad" = 0 ] && echo "test-fuzz: ok"; exit "$bad"
